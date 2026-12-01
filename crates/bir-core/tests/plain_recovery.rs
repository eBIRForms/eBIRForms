#![cfg(not(feature = "sqlcipher"))]

use std::io::{Seek, SeekFrom, Write};

use bir_core::db::Database;
use tempfile::NamedTempFile;

fn notice_path(database: &std::path::Path) -> std::path::PathBuf {
    let mut raw = database.as_os_str().to_owned();
    raw.push(".recovery-notice");
    std::path::PathBuf::from(raw)
}

fn notice_copy(database: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::read_to_string(notice_path(database))
        .ok()
        .map(|text| std::path::PathBuf::from(text.trim()))
}

fn damaged_file() -> NamedTempFile {
    let db_file = NamedTempFile::new().unwrap();
    Database::open(db_file.path()).unwrap().close().unwrap();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(db_file.path())
        .unwrap();
    file.seek(SeekFrom::Start(100)).unwrap();
    file.write_all(&[0; 2048]).unwrap();
    db_file
}

#[test]
fn confirmed_damage_quarantines_once_and_writes_the_notice_before_recreate() {
    let db_file = damaged_file();
    let (database, backup) = Database::open_or_recreate(db_file.path()).unwrap();
    let backup = backup.expect("confirmed damage is quarantined");
    assert!(backup.exists());
    assert!(db_file.path().exists());
    assert!(database.list_profiles().is_ok());
    assert_eq!(notice_copy(db_file.path()), Some(backup));
}

#[test]
fn an_unwritable_notice_means_no_fresh_database_and_the_file_is_put_back() {
    let db_file = damaged_file();
    let before = std::fs::read(db_file.path()).unwrap();
    std::fs::create_dir(notice_path(db_file.path())).unwrap();

    assert!(
        Database::open_or_recreate(db_file.path()).is_err(),
        "the fresh database is not created when the durable notice cannot be written"
    );
    assert_eq!(
        std::fs::read(db_file.path()).unwrap(),
        before,
        "the moved database is put back"
    );
    let name = db_file
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(
        !std::fs::read_dir(db_file.path().parent().unwrap())
            .unwrap()
            .flatten()
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&(name.clone() + ".corrupt-"))
            }),
        "no unnamed quarantine copy is left behind"
    );
}

#[test]
fn the_notice_survives_a_restart_until_dismissed() {
    let db_file = damaged_file();
    let (database, backup) = Database::open_or_recreate(db_file.path()).unwrap();
    let backup = backup.unwrap();
    drop(database);
    assert_eq!(notice_copy(db_file.path()), Some(backup));
    let reopened = Database::open(db_file.path()).unwrap();
    drop(reopened);
    assert!(notice_copy(db_file.path()).is_some());
    std::fs::remove_file(notice_path(db_file.path())).unwrap();
    assert_eq!(notice_copy(db_file.path()), None);
}

#[test]
fn a_newer_schema_version_is_refused_and_never_quarantined() {
    let db_file = NamedTempFile::new().unwrap();
    Database::open(db_file.path()).unwrap().close().unwrap();
    let conn = rusqlite::Connection::open(db_file.path()).unwrap();
    conn.pragma_update(None, "user_version", 999i32).unwrap();
    drop(conn);
    let before = std::fs::read(db_file.path()).unwrap();
    let error = match Database::open_or_recreate(db_file.path()) {
        Ok(_) => panic!("a newer database opened"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("newer version"), "{error}");
    assert!(error.to_string().contains("Update the app"), "{error}");
    assert_eq!(std::fs::read(db_file.path()).unwrap(), before);
}

#[test]
fn nothing_is_deleted_on_the_fourth_quarantine() {
    let db_file = NamedTempFile::new().unwrap();
    for _ in 0..4 {
        Database::open(db_file.path()).unwrap().close().unwrap();
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(db_file.path())
            .unwrap();
        file.seek(SeekFrom::Start(100)).unwrap();
        file.write_all(&[0; 2048]).unwrap();
        drop(file);
        let (_db, backup) = Database::open_or_recreate(db_file.path()).unwrap();
        assert!(backup.unwrap().exists());
    }
    let parent = db_file.path().parent().unwrap();
    let name = db_file
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let entries = std::fs::read_dir(parent)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let copies = entries
        .iter()
        .filter(|entry| {
            entry.starts_with(&(name.clone() + ".corrupt-"))
                && !entry.ends_with("-wal")
                && !entry.ends_with("-shm")
        })
        .count();
    assert_eq!(copies, 4, "no quarantine copy is pruned");
    assert!(entries.len() >= copies, "sidecar copies are kept too");
}

#[test]
fn busy_and_io_errors_never_quarantine() {
    let db_file = NamedTempFile::new().unwrap();
    Database::open(db_file.path()).unwrap().close().unwrap();
    let before = std::fs::read(db_file.path()).unwrap();
    let mut locker = rusqlite::Connection::open(db_file.path()).unwrap();
    let transaction = locker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)
        .unwrap();
    transaction
        .execute("CREATE TABLE IF NOT EXISTS busy_probe (id INTEGER)", [])
        .unwrap();
    let busy = Database::open_or_recreate(db_file.path());
    drop(transaction);
    drop(locker);
    assert!(busy.is_err(), "a locked database is an error, not damage");
    assert_eq!(std::fs::read(db_file.path()).unwrap(), before);

    let folder = tempfile::tempdir().unwrap();
    let directory_as_db = folder.path().join("not-a-file");
    std::fs::create_dir(&directory_as_db).unwrap();
    assert!(Database::open_or_recreate(&directory_as_db).is_err());
    assert!(
        directory_as_db.is_dir(),
        "an I/O error left the path untouched"
    );
}

#[test]
fn serve_refuses_while_the_notice_is_present() {
    let db_file = NamedTempFile::new().unwrap();
    Database::open(db_file.path()).unwrap().close().unwrap();
    let notice = notice_path(db_file.path());
    std::fs::write(&notice, db_file.path().display().to_string()).unwrap();
    let error = match bir_core::db::open_serve_database_at(db_file.path()) {
        Ok(_) => panic!("serve opened under a recovery notice"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("must be dismissed"), "{error}");
}

#[test]
fn the_send_worker_is_paused_while_the_notice_is_present() {
    let db_file = NamedTempFile::new().unwrap();
    bir_core::db::set_open_room_database(Some(db_file.path().to_path_buf()));
    let notice = notice_path(db_file.path());
    std::fs::write(&notice, db_file.path().display().to_string()).unwrap();
    assert!(bir_core::background_cron::submission_paused());
    std::fs::remove_file(notice_path(db_file.path())).unwrap();
    assert!(!bir_core::background_cron::submission_paused());
    bir_core::db::set_open_room_database(None);
}
