use crate::db::{Database, DbError};
use crate::private_temp::PrivateTempDir;
use crate::tax_profile::TaxProfileError;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;

/// Write `tin`'s profile archive. Like every profile archive it carries no
/// credential and no profile or provider row id (see `write_profile_to_zip`).
///
/// Exporting a profile whose taxpayer has a PIN requires that PIN (the
/// maintainer's 2026-10-20 decision): the check runs before the archive file
/// is created, so a refusal leaves nothing on disk. A taxpayer without a PIN
/// — one with only an authenticator included — exports ungated.
pub fn export_profile_data(
    db: &Database,
    tin: &str,
    export_file: &Path,
    pin: Option<&str>,
) -> Result<(), DbError> {
    check_export_pin(db, tin, pin)?;
    write_profile_zip(db, tin, export_file)
}

/// The administrator's delete-with-backup export — bir-shell's
/// `export_and_delete_profile` is its one caller: the same archive
/// [`export_profile_data`] writes, without the taxpayer PIN gate, because
/// that flow already confirmed the administrator's app-lock credential and
/// its save dialog is the deletion's confirmation.
pub fn export_profile_backup_as_admin(
    db: &Database,
    tin: &str,
    export_file: &Path,
) -> Result<(), DbError> {
    write_profile_zip(db, tin, export_file)
}

/// The gate [`export_profile_data`] applies before it creates `export_file`:
/// when the profile's taxpayer (the TIN root's `taxpayers` row) has a
/// `pin_hash`, `pin` must match it. A missing taxpayer row means no PIN to
/// check, and a taxpayer without a `pin_hash` — including one with only an
/// authenticator — is ungated.
///
/// `taxpayers.pin_hash` is authoritative when it holds a PIN. A legacy
/// `profile_pin_hash` still sitting on the profile row — what the desktop
/// profile manager writes until the next launch's v22 repair lifts it onto
/// the taxpayer — gates the export the same way, so a PIN is never bypassed
/// between the save that sets it and the open that lifts it.
fn check_export_pin(db: &Database, tin: &str, pin: Option<&str>) -> Result<(), DbError> {
    let Some(pin_hash) = client_pin_hash(db, tin)? else {
        return Ok(());
    };
    match pin {
        None => Err(DbError::PinRequired),
        // Either form: the Argon2id string, or the old SHA-256 value until its first match rehashes it.
        Some(pin) if crate::pin::check(&pin_hash, pin).is_ok_and(crate::pin::Check::matched) => {
            Ok(())
        }
        Some(_) => Err(DbError::PinMismatch),
    }
}

/// The PIN that gates the profile `tin`, as stored: its taxpayer's `pin_hash`, else a branch copy
/// (`profile_pin_hash`) still on the profile row ([`check_export_pin`]). `None`: no PIN to check.
pub fn client_pin_hash(db: &Database, tin: &str) -> Result<Option<String>, DbError> {
    let root: String = tin.chars().filter(|c| c.is_ascii_digit()).take(9).collect();
    let stored = match db.taxpayer_credentials(&root) {
        Ok(credentials) => credentials.pin_hash,
        Err(TaxProfileError::NotFound(_) | TaxProfileError::Invalid(_)) => None,
        Err(TaxProfileError::Db(error)) => return Err(error),
        Err(error) => return Err(DbError::Other(error.to_string())),
    };
    Ok(match stored {
        Some(hash) => Some(hash),
        None => db
            .get_profile(tin)?
            .and_then(|mut profile| profile.profile_pin_hash.take()),
    })
}

fn write_profile_zip(db: &Database, tin: &str, export_file: &Path) -> Result<(), DbError> {
    let file = fs::File::create(export_file)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    write_profile_to_zip(&mut zip, db, tin, "", options)?;

    zip.finish().map_err(|e| DbError::Other(e.to_string()))?;

    Ok(())
}

/// Write every profile's archive under `Profiles/<tin>/`, each without
/// credentials or row ids, as [`export_profile_data`] writes one.
pub fn export_all_profiles_data(db: &Database, export_file: &Path) -> Result<(), DbError> {
    let file = fs::File::create(export_file)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let profiles = db.list_profiles()?;
    for profile in profiles {
        let tin = profile.tin.full();
        let base_dir = format!("Profiles/{}/", tin);
        write_profile_to_zip(&mut zip, db, &tin, &base_dir, options)?;
    }

    zip.finish().map_err(|e| DbError::Other(e.to_string()))?;

    Ok(())
}

/// The account a backup was made by. It is metadata, never proof of identity: its purpose is
/// only to stop or warn before one account's backup is put into another account's room.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArchiveAccount {
    pub origin: String,
    pub user_id: String,
    pub practice: bool,
}

/// Append the archive's account mark. Existing zips are valid before this mark; its absence
/// therefore means an older backup, not a same-account backup.
pub fn write_archive_account(path: &Path, account: &ArchiveAccount) -> Result<(), DbError> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut zip = zip::ZipWriter::new_append(file)?;
    zip.start_file("account.json", SimpleFileOptions::default())?;
    zip.write_all(serde_json::to_string_pretty(account)?.as_bytes())?;
    zip.finish()?;
    Ok(())
}

/// Read the archive's account mark, if it carries one.
pub fn read_archive_account(path: &Path) -> Result<Option<ArchiveAccount>, DbError> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let Ok(mut entry) = zip.by_name("account.json") else {
        return Ok(None);
    };
    let mut text = String::new();
    entry.read_to_string(&mut text)?;
    Ok(Some(serde_json::from_str(&text)?))
}

/// One profile's archive entries under `base_dir`.
///
/// A profile export carries no credentials: profile.json has none of the
/// five credential keys, and data_providers.json has each provider's
/// provider_id and name only. Nor does it carry the profile's or a
/// provider's row id, which names a row in this database and means nothing
/// in another. The full database backup ([`export_database_zip`]) is a
/// whole-database copy by design and keeps everything.
fn write_profile_to_zip<W: Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    db: &Database,
    tin: &str,
    base_dir: &str,
    options: SimpleFileOptions,
) -> Result<(), DbError> {
    // 0. Manifest — version tracks Cargo.toml package version
    let manifest = serde_json::json!({
        "export_version": env!("CARGO_PKG_VERSION"),
        "exported_at": chrono::Utc::now().to_rfc3339(),
    });
    zip.start_file(format!("{}manifest.json", base_dir), options)?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;

    // 1. Profile JSON, without the credentials and the row id
    if let Some(mut profile) = db.get_profile_by_tin(tin)? {
        let mut record = profile.record_without_credentials()?;
        if let Some(fields) = record.as_object_mut() {
            fields.remove("id");
            // The Buwiz address and the copy state are the account's, written
            // only by the account sync: a backup never carries them, and a
            // restore never fills them in.
            fields.remove("confirmation_email");
            fields.remove("copy");
        }
        let profile_json = serde_json::to_string_pretty(&record)?;
        zip.start_file(format!("{}profile.json", base_dir), options)?;
        zip.write_all(profile_json.as_bytes())?;
    }

    // 2. Submissions JSON
    let submissions = db.list_submissions_for_tin(tin)?;
    let submissions_json = serde_json::to_string_pretty(&submissions)?;
    zip.start_file(format!("{}submissions.json", base_dir), options)?;
    zip.write_all(submissions_json.as_bytes())?;

    // 3. Drafts JSON
    let mut drafts_stmt = db
        .conn
        .prepare("SELECT form_code, taxable_year, quarter, status, data_json, updated_at, period_key FROM form_drafts WHERE tin = ?1")?;
    let drafts_iter = drafts_stmt.query_map([tin], |row| {
        Ok(serde_json::json!({
            "form_code": row.get::<_, String>(0)?,
            "taxable_year": row.get::<_, i64>(1)?,
            "quarter": row.get::<_, Option<i64>>(2)?,
            "status": row.get::<_, String>(3)?,
            "data_json": row.get::<_, String>(4)?,
            "updated_at": row.get::<_, String>(5)?,
            "period_key": row.get::<_, Option<String>>(6)?,
        }))
    })?;
    let mut drafts = Vec::new();
    for d in drafts_iter.flatten() {
        drafts.push(d);
    }
    let drafts_json = serde_json::to_string_pretty(&drafts)?;
    zip.start_file(format!("{}drafts.json", base_dir), options)?;
    zip.write_all(drafts_json.as_bytes())?;

    // 4. Receipts JSON and HTMLs. #860: an original and its amendment share one filename,
    // so each row's zip entry is its own (`file` is the receipt's real filename, `as` the
    // entry it is stored under); a bare filename is used while it is unique.
    let mut stmt = db
        .conn
        .prepare("SELECT id, filename, raw_text, raw_html, auth_trusted_header, auth_dkim_result, auth_dkim_domain, auth_dkim_aligned, auth_spf_result, auth_spf_domain, auth_spf_aligned, auth_dmarc_result, auth_dmarc_domain, auth_dmarc_aligned FROM submission_receipts WHERE tin = ?1 ORDER BY id")?;
    let receipts_iter = stmt.query_map([tin], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<bool>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, Option<bool>>(7)?,
            row.get::<_, Option<String>>(8)?,
            row.get::<_, Option<String>>(9)?,
            row.get::<_, Option<bool>>(10)?,
            row.get::<_, Option<String>>(11)?,
            row.get::<_, Option<String>>(12)?,
            row.get::<_, Option<bool>>(13)?,
        ))
    })?;

    let mut receipts_metadata = Vec::new();
    let mut legacy_entries: Vec<String> = Vec::new();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    for receipt_res in receipts_iter {
        let (
            id,
            filename,
            raw_text,
            raw_html,
            auth_trusted_header,
            auth_dkim_result,
            auth_dkim_domain,
            auth_dkim_aligned,
            auth_spf_result,
            auth_spf_domain,
            auth_spf_aligned,
            auth_dmarc_result,
            auth_dmarc_domain,
            auth_dmarc_aligned,
        ) = receipt_res?;
        let entry_base = if taken.insert(filename.clone()) {
            filename.clone()
        } else {
            format!("{filename}~{id}")
        };
        if entry_base == filename {
            legacy_entries.push(filename.clone());
        }
        let authentication = auth_trusted_header.map(|trusted_header| {
            serde_json::json!({
                "trusted_header": trusted_header,
                "dkim_result": auth_dkim_result,
                "dkim_domain": auth_dkim_domain,
                "dkim_aligned": auth_dkim_aligned,
                "spf_result": auth_spf_result,
                "spf_domain": auth_spf_domain,
                "spf_aligned": auth_spf_aligned,
                "dmarc_result": auth_dmarc_result,
                "dmarc_domain": auth_dmarc_domain,
                "dmarc_aligned": auth_dmarc_aligned,
            })
        });
        receipts_metadata.push(
            serde_json::json!({"file": filename, "as": entry_base, "authentication": authentication}),
        );
        zip.start_file(format!("{}Receipts/{}.txt", base_dir, entry_base), options)?;
        zip.write_all(raw_text.as_bytes())?;
        if let Some(html) = raw_html {
            zip.start_file(format!("{}Receipts/{}.html", base_dir, entry_base), options)?;
            zip.write_all(html.as_bytes())?;
        }
    }

    // Two manifests, because the previous version reads `receipts_manifest.json` as a
    // plain list of strings and there is no archive versioning it would refuse on: object
    // entries there would make it restore NO receipts, silently. The legacy file stays a
    // string list — one plain entry per distinct filename, which is all its schema can
    // hold (UNIQUE(filename) there) — and the object form, which carries every receipt of
    // an amended filing, lives beside it in `receipts_manifest_v2.json` for builds that
    // know it. Every receipt a previous version can hold still restores in it.
    let metadata_json = serde_json::to_string_pretty(&receipts_metadata)?;
    zip.start_file(format!("{}receipts_manifest_v2.json", base_dir), options)?;
    zip.write_all(metadata_json.as_bytes())?;
    let legacy_json = serde_json::to_string_pretty(&legacy_entries)?;
    zip.start_file(format!("{}receipts_manifest.json", base_dir), options)?;
    zip.write_all(legacy_json.as_bytes())?;

    // 5. Data Providers JSON: each provider's provider_id and name only,
    // read without its credentials, in `Database::get_data_providers` order
    let mut providers_stmt = db.conn.prepare(
        "SELECT provider_id, name FROM data_providers
         WHERE profile_tin = ?1 ORDER BY created_at DESC",
    )?;
    let providers = providers_stmt
        .query_map([tin], |row| {
            Ok(serde_json::json!({
                "provider_id": row.get::<_, String>(0)?,
                "name": row.get::<_, String>(1)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if !providers.is_empty() {
        let providers_json = serde_json::to_string_pretty(&providers)?;
        zip.start_file(format!("{}data_providers.json", base_dir), options)?;
        zip.write_all(providers_json.as_bytes())?;
    }

    // 6. The branch's tax years: each year's forms list (the active codes,
    // an empty list for a year with none) and its stored facts record.
    let years = crate::db::taxpayers::query_tax_years(&db.conn, tin)
        .map_err(|error| DbError::Other(error.to_string()))?;
    // The forms list stays the legacy bare array of codes, so an archive of
    // this build still imports into a released app. Each year's updated_at
    // (the newest of its rows) travels in the separate yearly_forms_meta.json,
    // which older readers never look for.
    let mut yearly_forms = std::collections::BTreeMap::new();
    let mut yearly_forms_meta = std::collections::BTreeMap::new();
    for year in years {
        yearly_forms.insert(year.to_string(), db.active_form_codes_for_year(tin, year)?);
        let updated_at: Option<String> = db
            .conn
            .query_row(
                "SELECT MAX(updated_at) FROM per_year_forms WHERE tin = ?1 AND taxable_year = ?2",
                rusqlite::params![tin, i64::from(year)],
                |row| row.get(0),
            )
            .unwrap_or(None);
        if let Some(updated_at) = updated_at {
            yearly_forms_meta.insert(year.to_string(), updated_at);
        }
    }
    zip.start_file(format!("{}yearly_forms.json", base_dir), options)?;
    zip.write_all(serde_json::to_string_pretty(&yearly_forms)?.as_bytes())?;
    zip.start_file(format!("{}yearly_forms_meta.json", base_dir), options)?;
    zip.write_all(serde_json::to_string_pretty(&yearly_forms_meta)?.as_bytes())?;
    // Each year's facts record carries the record's own updated_at as a key
    // beside the facts. It is not part of YearFacts: readers of either shape
    // parse the facts themselves.
    let mut facts_stmt = db
        .conn
        .prepare("SELECT taxable_year, updated_at FROM year_facts WHERE tin = ?1")?;
    let facts_timestamps: std::collections::BTreeMap<i64, String> = facts_stmt
        .query_map([tin], |row| Ok((row.get(0)?, row.get(1)?)))?
        .filter_map(|row| row.ok())
        .collect();
    let year_facts: std::collections::BTreeMap<String, serde_json::Value> =
        crate::db::taxpayers::year_facts_for_export(&db.conn, tin)?
            .into_iter()
            .map(|(year, facts)| {
                let mut value = serde_json::to_value(&facts).unwrap_or_default();
                if let (Some(object), Some(updated_at)) = (
                    value.as_object_mut(),
                    facts_timestamps.get(&i64::from(year)),
                ) {
                    object.insert(
                        "updated_at".to_string(),
                        serde_json::Value::String(updated_at.clone()),
                    );
                }
                (year.to_string(), value)
            })
            .collect();
    zip.start_file(format!("{}year_facts.json", base_dir), options)?;
    zip.write_all(serde_json::to_string_pretty(&year_facts)?.as_bytes())?;

    Ok(())
}

pub fn export_database_zip(db: &Database, zip_path: &Path) -> Result<(), DbError> {
    // Copy the current DB to a temporary unencrypted DB, then zip it.
    with_plaintext_copy(
        "bir_unencrypted",
        |temp_db_path| write_plaintext_copy(db, temp_db_path),
        |temp_db_path| zip_plaintext_database(temp_db_path, zip_path),
    )
}

/// Run `write` to put a plain copy of a database into a new, empty file, then
/// `then` on it. The file (0600) is in a private folder made for this call in
/// the temp folder (0700; see [`PrivateTempDir`]), which goes with everything
/// in it on every way out, success or error.
fn with_plaintext_copy(
    prefix: &str,
    write: impl FnOnce(&Path) -> Result<(), DbError>,
    then: impl FnOnce(&Path) -> Result<(), DbError>,
) -> Result<(), DbError> {
    let folder = PrivateTempDir::new(prefix)?;
    let (temp_db_path, file) = folder.create_file("bir_data.db")?;
    drop(file);
    write(&temp_db_path)?;
    then(&temp_db_path)
}

/// SQLCipher build: export the encrypted DB into a new unencrypted file.
#[cfg(feature = "sqlcipher")]
fn write_plaintext_copy(db: &Database, temp_db_path: &Path) -> Result<(), DbError> {
    db.conn.execute(
        "ATTACH DATABASE ?1 AS plaintext KEY '';",
        rusqlite::params![path_as_utf8(temp_db_path)?],
    )?;
    let exported = (|| -> Result<(), DbError> {
        let mut stmt = db.conn.prepare("SELECT sqlcipher_export('plaintext');")?;
        let _ = stmt.query([])?.next()?;
        drop(stmt);
        copy_schema_version(&db.conn, "main", "plaintext")
    })();
    // Detach on every way out: left attached to the live connection,
    // "plaintext" would make every later export fail until a restart. The
    // first error is the one reported.
    let detached = db.conn.execute("DETACH DATABASE plaintext;", []);
    exported?;
    detached?;
    Ok(())
}

/// Give the attached database `to` the `user_version` of `from`.
/// `sqlcipher_export` copies the schema and the rows but not the version, and
/// a database that says 0 is migrated again from the start at its next open
/// (see `version_by_shape` in `db/migrations.rs`).
#[cfg(feature = "sqlcipher")]
pub(crate) fn copy_schema_version(
    conn: &rusqlite::Connection,
    from: &str,
    to: &str,
) -> Result<(), DbError> {
    let version: i32 =
        conn.query_row(&format!("PRAGMA {from}.user_version"), [], |row| row.get(0))?;
    conn.execute_batch(&format!("PRAGMA {to}.user_version = {version};"))?;
    Ok(())
}

/// Plain build: the DB is already plain SQLite, and there is no
/// `sqlcipher_export`. `VACUUM INTO` writes a consistent, compact copy into a
/// new file without touching the source.
#[cfg(not(feature = "sqlcipher"))]
fn write_plaintext_copy(db: &Database, temp_db_path: &Path) -> Result<(), DbError> {
    db.conn.execute(
        "VACUUM INTO ?1;",
        rusqlite::params![path_as_utf8(temp_db_path)?],
    )?;
    Ok(())
}

/// Exports an existing database while the source is opened with `mode=ro`.
///
/// Unlike [`export_database_zip`], this path does not open the source through the normal
/// application lifecycle, so it cannot create, migrate, recover, or write the live database.
pub fn export_existing_database_zip(
    source_database: &Path,
    zip_path: &Path,
) -> Result<(), DbError> {
    if !source_database.is_file() {
        return Err(DbError::Other(format!(
            "Database does not exist: {}",
            source_database.display()
        )));
    }

    crate::db::ensure_openable_file(source_database)?;

    with_plaintext_copy(
        "bir_read_only_export",
        |temp_db_path| write_plaintext_copy_of_existing(source_database, temp_db_path),
        |temp_db_path| zip_plaintext_database(temp_db_path, zip_path),
    )
}

/// SQLCipher build: attach the encrypted source read-only and export it into
/// a new unencrypted file.
#[cfg(feature = "sqlcipher")]
fn write_plaintext_copy_of_existing(
    source_database: &Path,
    temp_db_path: &Path,
) -> Result<(), DbError> {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
        | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
        | rusqlite::OpenFlags::SQLITE_OPEN_URI;
    let connection = rusqlite::Connection::open_with_flags(temp_db_path, flags)?;
    let key_hex = Database::get_existing_master_key()?;
    let source_uri = sqlite_read_only_uri(source_database)?;

    connection.execute(
        &format!(
            "ATTACH DATABASE ?1 AS encrypted_source KEY \"x'{}'\";",
            key_hex
        ),
        rusqlite::params![source_uri],
    )?;
    let _: i64 = connection.query_row(
        "SELECT count(*) FROM encrypted_source.sqlite_master",
        [],
        |row| row.get(0),
    )?;
    let mut statement =
        connection.prepare("SELECT sqlcipher_export('main', 'encrypted_source');")?;
    let _ = statement.query([])?.next()?;
    drop(statement);
    copy_schema_version(&connection, "encrypted_source", "main")?;
    connection.execute("DETACH DATABASE encrypted_source;", [])?;
    drop(connection);
    Ok(())
}

/// Plain build: open the source read-only (`mode=ro`) and `VACUUM INTO` a new
/// file. The source is never written.
#[cfg(not(feature = "sqlcipher"))]
fn write_plaintext_copy_of_existing(
    source_database: &Path,
    temp_db_path: &Path,
) -> Result<(), DbError> {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI;
    let connection =
        rusqlite::Connection::open_with_flags(sqlite_read_only_uri(source_database)?, flags)?;
    let _: i64 =
        connection.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    connection.execute(
        "VACUUM INTO ?1;",
        rusqlite::params![path_as_utf8(temp_db_path)?],
    )?;
    Ok(())
}

fn path_as_utf8(path: &Path) -> Result<&str, DbError> {
    path.to_str()
        .ok_or_else(|| DbError::Other("Database path is not valid UTF-8".into()))
}

fn sqlite_read_only_uri(path: &Path) -> Result<String, DbError> {
    let normalized = path_as_utf8(path)?.replace('\\', "/");
    let mut encoded = String::with_capacity(normalized.len());
    for byte in normalized.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~' | b':') {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            write!(&mut encoded, "%{byte:02X}")
                .map_err(|error| DbError::Other(error.to_string()))?;
        }
    }
    Ok(format!("file:{encoded}?mode=ro"))
}

fn zip_plaintext_database(database_path: &Path, zip_path: &Path) -> Result<(), DbError> {
    let mut file = fs::File::create(zip_path)?;
    let mut zip = zip::ZipWriter::new(&mut file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("bir_data.db", options)
        .map_err(|e| DbError::Other(e.to_string()))?;

    let mut db_file = fs::File::open(database_path)?;
    let mut buffer = Vec::new();
    db_file.read_to_end(&mut buffer)?;

    zip.write_all(&buffer)
        .map_err(|e| DbError::Other(e.to_string()))?;
    zip.finish().map_err(|e| DbError::Other(e.to_string()))?;

    Ok(())
}

#[cfg(test)]
mod tests {

    /// An archive a build with #866 writes must still restore in the PREVIOUS build, whose
    /// import reads the receipts manifest as a plain list of strings: the object entries are
    /// not parseable there, so every receipt would be lost silently. The manifest must stay
    /// a legacy string list naming real zip entries; the object form moves to its own file.
    #[test]
    fn an_archive_stays_restorable_by_the_previous_version() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let archive_path = directory.path().join("profile.zip");
        let db = Database::open_in_memory_for_tests().unwrap();
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let tin = profile.tin.full();
        db.save_profile(profile).unwrap();
        for (day, text) in [(13u32, "original receipt"), (20u32, "amendment receipt")] {
            let receipt = crate::receipt::BirReceiptConfirmation {
                filename: "00000000000000-1601Cv2018-102026.xml".to_string(),
                date_received: chrono::NaiveDate::from_ymd_opt(2026, 11, day).unwrap(),
                time_received: chrono::NaiveTime::from_hms_opt(7, 13, 0).unwrap(),
                source_from: None,
                raw_text: text.to_string(),
                raw_html: None,
            };
            db.save_submission_receipt(&receipt).unwrap();
        }
        export_profile_data(&db, &tin, &archive_path, None).unwrap();
        let archive_file = fs::File::open(&archive_path).unwrap();
        let mut archive = zip::ZipArchive::new(archive_file).unwrap();
        let mut manifest_json = String::new();
        archive
            .by_name("receipts_manifest.json")
            .unwrap()
            .read_to_string(&mut manifest_json)
            .unwrap();
        // the previous version's exact read: a plain list of strings
        let legacy: Result<Vec<String>, _> = serde_json::from_str(&manifest_json);
        let legacy = legacy.unwrap_or_else(|_| {
            panic!("the previous version restores no receipt from this manifest: {manifest_json}")
        });
        assert!(!legacy.is_empty(), "the legacy manifest names the receipts");
        for entry in &legacy {
            let mut text = String::new();
            archive
                .by_name(&format!("Receipts/{entry}.txt"))
                .unwrap_or_else(|_| panic!("{entry} names a real zip entry"))
                .read_to_string(&mut text)
                .unwrap();
        }
    }

    #[test]
    fn a_profile_export_carries_no_inbox_verification_marker() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let archive_path = directory.path().join("profile.zip");
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_auth_method = crate::profile::EmailAuthMethod::AppPassword;
        profile.imap_app_password = Some("fixture-password".to_string());
        let key = profile.ensure_imap_app_password_credential_key().unwrap();
        profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
        let tin = profile.tin.full();
        db.save_profile(profile).unwrap();
        export_profile_data(&db, &tin, &archive_path, None).unwrap();
        let archive_file = fs::File::open(&archive_path).unwrap();
        let mut archive = zip::ZipArchive::new(archive_file).unwrap();
        let mut json = String::new();
        archive
            .by_name("profile.json")
            .unwrap()
            .read_to_string(&mut json)
            .unwrap();
        for key in [
            "imap_app_password_credential_id",
            "imap_app_password_verified_key",
            "imap_app_password_verified_at",
        ] {
            assert!(!json.contains(key), "export carried {key}");
        }
    }

    use super::*;

    #[test]
    fn read_only_source_can_be_exported_without_mutation() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let source_path = directory.path().join("source.db");
        let archive_path = directory.path().join("backup.zip");
        let extracted_path = directory.path().join("extracted.db");

        let source = Database::open(&source_path).expect("create encrypted source");
        source
            .set_setting("export_probe", "preserved")
            .expect("seed source");
        source.close().expect("close encrypted source");

        export_existing_database_zip(&source_path, &archive_path)
            .expect("export source through a read-only attachment");

        let read_only =
            Database::open_existing_read_only(&source_path).expect("reopen source read-only");
        assert_eq!(
            read_only
                .get_setting("export_probe")
                .expect("read preserved source value"),
            Some("preserved".to_string())
        );

        let archive_file = fs::File::open(&archive_path).expect("open exported archive");
        let mut archive = zip::ZipArchive::new(archive_file).expect("read exported archive");
        let mut database_entry = archive.by_name("bir_data.db").expect("database entry");
        let mut extracted_file = fs::File::create(&extracted_path).expect("create extracted file");
        std::io::copy(&mut database_entry, &mut extracted_file).expect("extract database");

        let extracted = rusqlite::Connection::open(&extracted_path).expect("open plaintext export");
        let value: String = extracted
            .query_row(
                "SELECT value FROM settings WHERE key = 'export_probe'",
                [],
                |row| row.get(0),
            )
            .expect("read exported value");
        assert_eq!(value, "preserved");
    }

    /// The permission bits of `path`.
    #[cfg(unix)]
    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// The whole database's plain copy is made in a folder of its own in the
    /// temp folder that only this user can open (0700), as a file only this
    /// user can read (0600), and the folder goes after an export and after a
    /// failure. (It was a 0644 file straight in the temp folder.)
    #[cfg(unix)]
    #[test]
    fn a_database_export_stages_its_plain_copy_privately_and_leaves_nothing_behind() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let temp = directory.path().join("temp");
        fs::create_dir(&temp).unwrap();
        let empty = |folder: &Path| fs::read_dir(folder).unwrap().next().is_none();
        let db = Database::open(directory.path().join("live.db")).expect("live database");
        db.set_setting("export_probe", "private").expect("seed");
        let archive = directory.path().join("backup.zip");

        crate::private_temp::with_root(&temp, || {
            // During the export: the folder and the copy, as the zip step sees them.
            let mut seen = None;
            with_plaintext_copy(
                "bir_unencrypted",
                |copy| write_plaintext_copy(&db, copy),
                |copy| {
                    let folder = copy.parent().unwrap();
                    seen = Some((
                        folder.parent() == Some(temp.as_path()),
                        mode_of(folder),
                        mode_of(copy),
                        fs::metadata(copy).unwrap().len() > 0,
                    ));
                    zip_plaintext_database(copy, &archive)
                },
            )
            .expect("export");
            assert_eq!(
                seen,
                Some((true, 0o700, 0o600, true)),
                "(in temp, folder, file, written)"
            );
            assert!(empty(&temp), "nothing left after an export");

            let forced = with_plaintext_copy(
                "bir_unencrypted",
                |copy| write_plaintext_copy(&db, copy),
                |_| Err(DbError::Other("forced".into())),
            );
            assert!(forced.is_err());
            assert!(empty(&temp), "nothing left after a failure");

            // The public paths, through to the end and failing at the zip (no such folder).
            export_database_zip(&db, &archive).expect("export");
            assert!(empty(&temp), "nothing left after export_database_zip");
            let nowhere = directory.path().join("missing").join("backup.zip");
            export_database_zip(&db, &nowhere).expect_err("no folder for the zip");
            assert!(
                empty(&temp),
                "nothing left after a failed export_database_zip"
            );
        });
        db.close().expect("close");
        let source = directory.path().join("live.db");
        crate::private_temp::with_root(&temp, || {
            export_existing_database_zip(&source, &archive).expect("read-only export");
            let nowhere = directory.path().join("missing").join("backup.zip");
            export_existing_database_zip(&source, &nowhere).expect_err("no folder for the zip");
        });
        assert!(empty(&temp), "nothing left after the read-only exports");
    }

    #[cfg(unix)]
    fn check_android_backup_staging(fail_zip: bool) {
        let directory = tempfile::tempdir().expect("temporary directory");
        let data_dir = directory.path().join("app-private-data");
        // Android platform::temp_dir() is the injected data_dir joined with tmp.
        let temp = data_dir.join("tmp");
        fs::create_dir_all(&temp).unwrap();
        let db = Database::open(data_dir.join("live.db")).expect("private database");
        db.set_setting("export_probe", "private Android backup")
            .unwrap();
        let archive = if fail_zip {
            directory.path().join("missing").join("backup.zip")
        } else {
            directory.path().join("backup.zip")
        };

        crate::private_temp::with_root(&temp, || {
            let mut staged = None;
            let result = with_plaintext_copy(
                "bir_unencrypted",
                |copy| write_plaintext_copy(&db, copy),
                |copy| {
                    let folder = copy.parent().unwrap();
                    assert_eq!(folder.parent(), Some(temp.as_path()));
                    assert!(copy.starts_with(&data_dir));
                    assert_ne!(folder.parent(), Some(std::env::temp_dir().as_path()));
                    assert_eq!(mode_of(folder), 0o700);
                    assert_eq!(mode_of(copy), 0o600);
                    assert!(fs::metadata(copy).unwrap().len() > 0);
                    staged = Some((folder.to_path_buf(), copy.to_path_buf()));
                    zip_plaintext_database(copy, &archive)
                },
            );
            assert_eq!(result.is_err(), fail_zip);
            let (folder, copy) = staged.expect("the ZIP step saw a populated private stage");
            assert!(!copy.exists(), "plaintext copy survived the export");
            assert!(
                !folder.exists(),
                "private staging folder survived the export"
            );
            assert!(fs::read_dir(&temp).unwrap().next().is_none());

            let result = export_database_zip(&db, &archive);
            assert_eq!(result.is_err(), fail_zip);
            assert_eq!(archive.exists(), !fail_zip);
            assert!(
                fs::read_dir(&temp).unwrap().next().is_none(),
                "the public database backup left private staging behind"
            );
        });
    }

    #[cfg(unix)]
    #[test]
    fn android_database_backup_staging_is_private_and_removed_after_success() {
        check_android_backup_staging(false);
    }

    #[cfg(unix)]
    #[test]
    fn android_database_backup_staging_is_private_and_removed_after_failure() {
        check_android_backup_staging(true);
    }

    /// A failed `sqlcipher_export` (here: its target is read-only) still
    /// detaches "plaintext" from the live connection, so the next export
    /// works. (Before, it stayed attached and every later export failed on the
    /// ATTACH until a restart.)
    #[cfg(all(unix, feature = "sqlcipher"))]
    #[test]
    fn a_failed_export_detaches_the_plain_copy() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().expect("temporary directory");
        let db = Database::open(directory.path().join("live.db")).expect("live database");
        db.set_setting("export_probe", "detached").expect("seed");
        let target = directory.path().join("read-only.db");
        fs::write(&target, b"").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o400)).unwrap();

        write_plaintext_copy(&db, &target).expect_err("a read-only target fails the export");
        let attached: Vec<String> = db
            .conn
            .prepare("PRAGMA database_list")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            !attached.iter().any(|name| name == "plaintext"),
            "{attached:?}"
        );

        let archive = directory.path().join("backup.zip");
        export_database_zip(&db, &archive).expect("the next export works");
        assert!(archive.is_file());
    }

    // ---------- a profile export carries no credential and no row id ----------

    use crate::integration::providers::ProviderConfig;
    use crate::profile::{PROFILE_CREDENTIAL_KEYS, TaxpayerProfile};
    use std::collections::BTreeMap;

    const TIN: &str = "12345678800000";

    /// Distinctive values stored on the profile, in `PROFILE_CREDENTIAL_KEYS`
    /// order.
    const PROFILE_SECRETS: [&str; 5] = [
        "export-totp-K7Q2",
        "export-pass-W9X4",
        "export-access-M3R8",
        "export-refresh-T5V1",
        "export-pin-hash-H6N3",
    ];

    /// Distinctive values stored as a provider's credentials.
    const PROVIDER_SECRETS: [&str; 2] = ["export-provider-key-R2S6", "export-provider-token-V7N5"];

    /// Every entry of the archive at `path`, as (name, contents).
    fn archive_entries(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        (0..archive.len())
            .map(|index| {
                let mut entry = archive.by_index(index).unwrap();
                let mut contents = Vec::new();
                entry.read_to_end(&mut contents).unwrap();
                (entry.name().to_string(), contents)
            })
            .collect()
    }

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    /// `TIN`'s profile as the export tests write it: credentials unset.
    fn export_sample() -> TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Export Sample Corp",
            "tin": { "segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000" },
            "rdo_code": "040",
            "line_of_business": "Retail",
            "registered_address": "1 Sample Street, Pasig",
            "zip_code": "1600",
            "phone": "0280000000",
            "email": "books@example.com",
            "default_form_type": "2551Q",
        }))
        .unwrap()
    }

    /// The account sync owns the Buwiz address and the copy state: neither
    /// enters a backup, and a restore never fills them in.
    #[test]
    fn a_backup_never_carries_the_lent_address_or_the_copy_state() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open_ephemeral().unwrap();
        let mut profile = export_sample();
        profile.confirmation_email = Some("123456788@buwiz.com".to_owned());
        profile.copy = Some(bir_submit::TinCopy::On {
            hint: "b***@example.com".to_owned(),
        });
        db.save_profile(profile).unwrap();

        let single = directory.path().join("profile.zip");
        export_profile_data(&db, TIN, &single, None).unwrap();
        let entries = archive_entries(&single);
        let (_, contents) = entries
            .iter()
            .find(|(name, _)| name == "profile.json")
            .expect("profile.json is in the archive");
        let record: serde_json::Value = serde_json::from_slice(contents).unwrap();
        assert!(record.get("confirmation_email").is_none());
        assert!(record.get("copy").is_none());
        assert!(
            !contains(contents, "buwiz.com") && !contains(contents, "b***@example.com"),
            "the lent values themselves are nowhere in the file"
        );

        // A restore into an empty database fills neither in.
        let restored_db = Database::open_ephemeral().unwrap();
        crate::import::import_profile_data(&restored_db, &single).unwrap();
        let restored = restored_db.get_profile_by_tin(TIN).unwrap().unwrap();
        assert_eq!(restored.confirmation_email, None);
        assert_eq!(restored.copy, None);
        assert_eq!(restored.full_name, "Export Sample Corp");
    }

    /// Both profile exports write profile.json without the five credential
    /// keys and without `id`, data_providers.json with each provider's
    /// provider_id and name only, and no stored secret in any entry's name or
    /// bytes. A failure names the entry and the key, never a value.
    #[test]
    fn a_profile_export_carries_no_credential_and_no_row_id() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open_ephemeral().unwrap();
        let mut profile = export_sample();
        let [totp, password, access, refresh, _pin] =
            PROFILE_SECRETS.map(|secret| Some(secret.to_string()));
        profile.totp_secret = totp;
        profile.imap_app_password = password;
        profile.oauth_access_token = access;
        profile.oauth_refresh_token = refresh;
        // A profile-row PIN gates this export, so what is stored is the hash
        // of the PIN the call below passes.
        let pin = "0817";
        let stored_pin_hash = crate::crypto::hash_pin(pin);
        profile.profile_pin_hash = Some(stored_pin_hash.clone());
        db.save_profile(profile).unwrap();
        db.save_data_provider(ProviderConfig {
            id: None,
            profile_tin: TIN.into(),
            provider_id: "generic".into(),
            name: "Books".into(),
            credentials: BTreeMap::from([
                ("api_key".to_string(), PROVIDER_SECRETS[0].to_string()),
                ("token".to_string(), PROVIDER_SECRETS[1].to_string()),
            ]),
        })
        .unwrap();

        let single = directory.path().join("profile.zip");
        export_profile_data(&db, TIN, &single, Some(pin)).unwrap();
        let all = directory.path().join("all-profiles.zip");
        export_all_profiles_data(&db, &all).unwrap();

        for (archive, base) in [(single, String::new()), (all, format!("Profiles/{TIN}/"))] {
            let entries = archive_entries(&archive);
            for (name, contents) in &entries {
                for (key, secret) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(PROFILE_SECRETS) {
                    let stored = if key == "profile_pin_hash" {
                        stored_pin_hash.as_str()
                    } else {
                        secret
                    };
                    assert!(
                        !name.contains(stored) && !contains(contents, stored),
                        "{name} carries the stored {key}"
                    );
                }
                for secret in PROVIDER_SECRETS {
                    assert!(
                        !name.contains(secret) && !contains(contents, secret),
                        "{name} carries a stored provider credential"
                    );
                }
            }
            let entry = |file: &str| -> serde_json::Value {
                let name = format!("{base}{file}");
                let (_, contents) = entries
                    .iter()
                    .find(|(entry, _)| *entry == name)
                    .unwrap_or_else(|| panic!("{name} is in the archive"));
                serde_json::from_slice(contents).unwrap()
            };
            let profile = entry("profile.json");
            for key in PROFILE_CREDENTIAL_KEYS.into_iter().chain(["id"]) {
                assert!(
                    profile.get(key).is_none(),
                    "{base}profile.json has the {key} key"
                );
            }
            assert_eq!(profile["full_name"], "Export Sample Corp");
            assert!(
                entry("data_providers.json")
                    == serde_json::json!([{ "provider_id": "generic", "name": "Books" }]),
                "{base}data_providers.json carries more than each provider's provider_id and name"
            );
        }
    }

    // ---------- a taxpayer PIN gates the export, decided 2026-10-20 ----------

    /// `TIN`'s profile in a database whose taxpayer row carries the hash of
    /// `pin` (or no PIN at all): what `check_export_pin` reads.
    fn db_with_taxpayer_pin(pin: Option<&str>) -> Database {
        let db = Database::open_ephemeral().unwrap();
        db.save_profile(export_sample()).unwrap();
        if let Some(pin) = pin {
            db.set_taxpayer_pin_hash("123456788", Some(&crate::crypto::hash_pin(pin)))
                .unwrap();
        }
        db
    }

    /// No PIN given: refused as `PinRequired` before the file exists; a wrong
    /// PIN: `PinMismatch` the same way; the right PIN writes the same
    /// credential-free archive.
    #[test]
    fn exporting_a_pinned_taxpayers_profile_needs_the_pin() {
        let directory = tempfile::tempdir().unwrap();
        let db = db_with_taxpayer_pin(Some("0817"));

        let missing = directory.path().join("no-pin.zip");
        let refusal = export_profile_data(&db, TIN, &missing, None).unwrap_err();
        assert!(matches!(refusal, DbError::PinRequired), "{refusal}");
        assert_eq!(
            refusal.to_string(),
            "This profile's PIN is required to export it."
        );
        assert!(!missing.exists(), "a refused export left a file");

        let wrong = directory.path().join("wrong-pin.zip");
        let refusal = export_profile_data(&db, TIN, &wrong, Some("1234")).unwrap_err();
        assert!(matches!(refusal, DbError::PinMismatch), "{refusal}");
        assert_eq!(refusal.to_string(), "Wrong PIN.");
        assert!(!wrong.exists(), "a refused export left a file");

        let right = directory.path().join("profile.zip");
        export_profile_data(&db, TIN, &right, Some("0817")).unwrap();
        let entries = archive_entries(&right);
        let (_, contents) = entries
            .iter()
            .find(|(name, _)| name == "profile.json")
            .expect("profile.json is in the archive");
        let profile: serde_json::Value = serde_json::from_slice(contents).unwrap();
        for key in PROFILE_CREDENTIAL_KEYS.into_iter().chain(["id"]) {
            assert!(profile.get(key).is_none(), "profile.json has the {key} key");
        }
    }

    /// A legacy `profile_pin_hash` still on the profile row — the desktop
    /// profile manager's store, lifted onto the taxpayer only at the next
    /// launch — gates the export the same way, and never overrules a PIN the
    /// taxpayer row holds.
    #[test]
    fn a_profile_row_pin_gates_the_export_until_it_is_lifted() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open_ephemeral().unwrap();
        let mut profile = export_sample();
        profile.profile_pin_hash = Some(crate::crypto::hash_pin("6810"));
        db.save_profile(profile).unwrap();

        let missing = directory.path().join("no-pin.zip");
        let refusal = export_profile_data(&db, TIN, &missing, None).unwrap_err();
        assert!(matches!(refusal, DbError::PinRequired), "{refusal}");
        assert!(!missing.exists(), "a refused export left a file");

        export_profile_data(
            &db,
            TIN,
            &directory.path().join("profile.zip"),
            Some("6810"),
        )
        .unwrap();

        // Once the taxpayer holds its own PIN, it alone answers the gate.
        db.set_taxpayer_pin_hash("123456788", Some(&crate::crypto::hash_pin("0817")))
            .unwrap();
        let stale = directory.path().join("stale.zip");
        let refusal = export_profile_data(&db, TIN, &stale, Some("6810")).unwrap_err();
        assert!(matches!(refusal, DbError::PinMismatch), "{refusal}");
        assert!(!stale.exists(), "a refused export left a file");
        export_profile_data(&db, TIN, &directory.path().join("ok.zip"), Some("0817")).unwrap();
    }

    /// With no PIN on the taxpayer the export is ungated — and an
    /// authenticator alone is not a PIN, so the gate stays off for it.
    #[test]
    fn a_taxpayer_without_a_pin_exports_ungated() {
        let directory = tempfile::tempdir().unwrap();
        let db = db_with_taxpayer_pin(None);
        export_profile_data(&db, TIN, &directory.path().join("plain.zip"), None).unwrap();

        db.set_taxpayer_totp_secret("123456788", Some("JBSWY3DPEHPK3PXP"))
            .unwrap();
        export_profile_data(&db, TIN, &directory.path().join("totp.zip"), None).unwrap();
        export_profile_data(&db, TIN, &directory.path().join("totp2.zip"), Some("9999")).unwrap();
    }

    /// The administrator's delete-with-backup export writes the archive
    /// without the taxpayer's PIN.
    #[test]
    fn the_admin_backup_exports_a_pinned_profile_without_the_pin() {
        let directory = tempfile::tempdir().unwrap();
        let db = db_with_taxpayer_pin(Some("0817"));
        let backup = directory.path().join("backup.zip");
        export_profile_backup_as_admin(&db, TIN, &backup).unwrap();
        assert!(
            archive_entries(&backup)
                .iter()
                .any(|(name, _)| name == "profile.json"),
            "the admin backup wrote the profile"
        );
    }
}
