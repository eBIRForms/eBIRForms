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
        .and_then(|text| text.lines().next().map(std::path::PathBuf::from))
}

fn open_recovering_confirmed_damage(
    path: &std::path::Path,
) -> Result<(Database, Option<std::path::PathBuf>), bir_core::db::DbError> {
    let _turn = bir_core::db::room_path_test_turn();
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    let result = Database::open_or_recreate(path);
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    result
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
    let (database, backup) = open_recovering_confirmed_damage(db_file.path()).unwrap();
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
        open_recovering_confirmed_damage(db_file.path()).is_err(),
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
    let (database, backup) = open_recovering_confirmed_damage(db_file.path()).unwrap();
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
        let (_db, backup) = open_recovering_confirmed_damage(db_file.path()).unwrap();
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
    let notice = std::fs::read_to_string(notice_path(db_file.path())).unwrap();
    assert_eq!(
        notice
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count(),
        4,
        "every quarantine adds its copy without overwriting the earlier notices"
    );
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
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bir_data.db");
    let notice = notice_path(&path);
    std::fs::write(&notice, path.display().to_string()).unwrap();
    let result = bir_core::db::open_serve_database_at(&path);
    assert!(result.is_err(), "serve opened under a recovery notice");
    assert!(
        !path.exists(),
        "the refusal happened before serve opened or created the database"
    );
}

#[test]
fn the_send_worker_is_paused_while_the_notice_is_present() {
    let _turn = bir_core::db::room_path_test_turn();
    let db_file = NamedTempFile::new().unwrap();
    bir_core::db::set_open_room_database(Some(db_file.path().to_path_buf()));
    let notice = notice_path(db_file.path());
    std::fs::write(&notice, db_file.path().display().to_string()).unwrap();
    assert!(bir_core::background_cron::submission_paused());
    std::fs::remove_file(notice_path(db_file.path())).unwrap();
    assert!(!bir_core::background_cron::submission_paused());
    bir_core::db::set_open_room_database(None);
}

fn append_suffix(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut raw = path.as_os_str().to_owned();
    raw.push(suffix);
    std::path::PathBuf::from(raw)
}

fn intent_path(database: &std::path::Path) -> std::path::PathBuf {
    append_suffix(database, ".recovery-intent")
}

fn damaged_path_in(folder: &std::path::Path) -> std::path::PathBuf {
    let path = folder.join("bir_data.db");
    Database::open(&path).unwrap().close().unwrap();
    let writer = rusqlite::Connection::open(&path).unwrap();
    let reader = rusqlite::Connection::open(&path).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let _: i64 = reader
        .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
        .unwrap();
    writer
        .execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('damaged_probe', 'kept')",
            [],
        )
        .unwrap();
    let wal = append_suffix(&path, "-wal");
    let shm = append_suffix(&path, "-shm");
    let preserved = tempfile::tempdir().unwrap();
    for (source, name) in [(&wal, "wal"), (&shm, "shm")] {
        std::fs::copy(source, preserved.path().join(name)).unwrap();
    }
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    writer.close().map_err(|(_, error)| error).unwrap();
    std::fs::copy(preserved.path().join("wal"), &wal).unwrap();
    std::fs::copy(preserved.path().join("shm"), &shm).unwrap();
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.seek(SeekFrom::Start(100)).unwrap();
    file.write_all(&[0; 2048]).unwrap();
    path
}

fn quarantine_copy_in(folder: &std::path::Path) -> std::path::PathBuf {
    let mut copies = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            name.contains(".corrupt-") && name.ends_with(".bak")
        })
        .collect::<Vec<_>>();
    copies.sort();
    assert_eq!(
        copies.len(),
        1,
        "expected one quarantine copy in {folder:?}"
    );
    copies.remove(0)
}

#[test]
fn a_crash_after_every_recovery_step_reconciles_before_the_next_open() {
    let _turn = bir_core::db::room_path_test_turn();
    for step in 0..=4 {
        let folder = tempfile::tempdir().unwrap();
        let path = damaged_path_in(folder.path());
        bir_core::db::set_recovery_open_failures_for_test(2);
        bir_core::db::set_recovery_crash_after_step_for_test(Some(step));
        bir_core::db::set_recovery_quick_check_problems_for_test(true);
        let interrupted = Database::open_or_recreate(&path);
        bir_core::db::set_recovery_quick_check_problems_for_test(false);
        bir_core::db::set_recovery_open_failures_for_test(0);
        bir_core::db::set_recovery_crash_after_step_for_test(None);
        assert!(interrupted.is_err(), "step {step} was not interrupted");
        assert!(intent_path(&path).is_file(), "step {step} wrote no intent");

        let (database, _) = Database::open_or_recreate(&path).unwrap();
        let copy = quarantine_copy_in(folder.path());
        assert!(copy.exists(), "step {step}: copy missing");
        assert!(
            append_suffix(&copy, "-wal").exists(),
            "step {step}: copy WAL missing"
        );
        assert!(
            append_suffix(&copy, "-shm").exists(),
            "step {step}: copy SHM missing"
        );
        assert!(path.exists(), "step {step}: fresh database missing");
        assert!(
            !intent_path(&path).exists(),
            "step {step}: intent not cleared"
        );
        assert!(bir_core::db::recovery_notice_present(&path));
        assert!(database.list_profiles().is_ok());
        drop(database);

        bir_core::db::set_open_room_database(Some(path.clone()));
        assert!(
            bir_core::background_cron::submission_paused(),
            "step {step}: the worker was not paused by the reconciled notice"
        );
        bir_core::db::set_open_room_database(None);
    }
}

#[test]
fn database_open_reconciles_an_intent_before_opening() {
    let _turn = bir_core::db::room_path_test_turn();
    let folder = tempfile::tempdir().unwrap();
    let path = damaged_path_in(folder.path());
    bir_core::db::set_recovery_open_failures_for_test(2);
    bir_core::db::set_recovery_crash_after_step_for_test(Some(1));
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    assert!(Database::open_or_recreate(&path).is_err());
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    bir_core::db::set_recovery_crash_after_step_for_test(None);

    let opened = Database::open(&path).unwrap();
    assert!(opened.list_profiles().is_ok());
    assert!(quarantine_copy_in(folder.path()).exists());
    assert!(bir_core::db::recovery_notice_present(&path));
    assert!(!intent_path(&path).exists());
}

#[test]
fn a_crash_after_the_fresh_open_with_a_live_wal_reopens_the_fresh_database() {
    let _turn = bir_core::db::room_path_test_turn();
    let folder = tempfile::tempdir().unwrap();
    let path = damaged_path_in(folder.path());
    bir_core::db::set_recovery_open_failures_for_test(2);
    bir_core::db::set_recovery_crash_after_step_for_test(Some(4));
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    assert!(Database::open_or_recreate(&path).is_err());
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    bir_core::db::set_recovery_crash_after_step_for_test(None);
    let copy = quarantine_copy_in(folder.path());
    assert!(path.exists(), "step 4 means the fresh main exists");

    let writer = rusqlite::Connection::open(&path).unwrap();
    let reader = rusqlite::Connection::open(&path).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let _: i64 = reader
        .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
        .unwrap();
    writer
        .execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('fresh_probe', 'kept')",
            [],
        )
        .unwrap();
    let wal = append_suffix(&path, "-wal");
    let shm = append_suffix(&path, "-shm");
    let preserved = tempfile::tempdir().unwrap();
    for (source, name) in [(&wal, "wal"), (&shm, "shm")] {
        std::fs::copy(source, preserved.path().join(name)).unwrap();
    }
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    writer.close().map_err(|(_, error)| error).unwrap();
    std::fs::copy(preserved.path().join("wal"), &wal).unwrap();
    std::fs::copy(preserved.path().join("shm"), &shm).unwrap();
    assert!(wal.exists(), "the live-WAL premise is missing");

    let reopened = Database::open(&path).unwrap();
    assert_eq!(
        reopened.get_setting("fresh_probe").unwrap(),
        Some("kept".to_owned()),
        "the fresh database lost its own WAL commit"
    );
    assert!(copy.exists(), "the set-aside copy did not survive");
    assert!(append_suffix(&copy, "-wal").exists());
}

#[test]
fn an_empty_or_unparseable_intent_is_no_intent_and_leaves_the_database_untouched() {
    for contents in [
        b"".as_slice(),
        b"not a recovery intent".as_slice(),
        b"\xff\xfe".as_slice(),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("bir_data.db");
        Database::open(&path).unwrap().close().unwrap();
        let before = std::fs::read(&path).unwrap();
        std::fs::write(intent_path(&path), contents).unwrap();

        let opened = Database::open(&path).unwrap();
        assert!(opened.list_profiles().is_ok());
        drop(opened);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(intent_path(&path).exists(), "the bad intent was hidden");
        assert!(
            std::fs::read_dir(folder.path())
                .unwrap()
                .flatten()
                .all(|entry| !entry.file_name().to_string_lossy().contains(".corrupt-")),
            "an invalid intent quarantined the file"
        );
    }
}

#[test]
fn step_zero_reconciliation_refuses_a_file_the_intent_does_not_name() {
    let _turn = bir_core::db::room_path_test_turn();
    let folder = tempfile::tempdir().unwrap();
    let path = damaged_path_in(folder.path());
    bir_core::db::set_recovery_open_failures_for_test(2);
    bir_core::db::set_recovery_crash_after_step_for_test(Some(0));
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    assert!(Database::open_or_recreate(&path).is_err());
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    bir_core::db::set_recovery_crash_after_step_for_test(None);

    std::fs::write(&path, b"a different file, not the damaged database").unwrap();
    assert!(
        Database::open(&path).is_err(),
        "a replaced file must not be renamed by the old intent"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"a different file, not the damaged database"
    );
    assert!(
        std::fs::read_dir(folder.path())
            .unwrap()
            .flatten()
            .all(|entry| !entry.file_name().to_string_lossy().contains(".corrupt-")),
        "the replacement was quarantined"
    );
}

#[test]
fn serve_refuses_after_reconciliation_writes_the_notice() {
    let _turn = bir_core::db::room_path_test_turn();
    let folder = tempfile::tempdir().unwrap();
    let path = damaged_path_in(folder.path());
    bir_core::db::set_recovery_open_failures_for_test(2);
    bir_core::db::set_recovery_crash_after_step_for_test(Some(1));
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    assert!(Database::open_or_recreate(&path).is_err());
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    bir_core::db::set_recovery_crash_after_step_for_test(None);
    assert!(!bir_core::db::recovery_notice_present(&path));

    assert!(
        bir_core::db::open_serve_database_at(&path).is_err(),
        "serve continued in the run that reconciled the quarantine"
    );
    assert!(bir_core::db::recovery_notice_present(&path));
}

#[test]
fn a_notice_directory_still_blocks_sending() {
    let _turn = bir_core::db::room_path_test_turn();
    let db_file = NamedTempFile::new().unwrap();
    bir_core::db::set_open_room_database(Some(db_file.path().to_path_buf()));
    std::fs::create_dir(notice_path(db_file.path())).unwrap();
    assert!(bir_core::background_cron::submission_paused());
    std::fs::remove_dir(notice_path(db_file.path())).unwrap();
    bir_core::db::set_open_room_database(None);
}

#[test]
fn a_crash_between_main_and_wal_keeps_every_row_with_the_copy() {
    let _turn = bir_core::db::room_path_test_turn();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bir_data.db");
    Database::open(&path).unwrap().close().unwrap();
    let writer = rusqlite::Connection::open(&path).unwrap();
    let reader = rusqlite::Connection::open(&path).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let _: i64 = reader
        .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
        .unwrap();
    writer
        .execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('quarantine_probe', 'kept')",
            [],
        )
        .unwrap();

    let preserved = tempfile::tempdir().unwrap();
    let wal = append_suffix(&path, "-wal");
    let shm = append_suffix(&path, "-shm");
    for (source, name) in [(&path, "main"), (&wal, "wal"), (&shm, "shm")] {
        std::fs::copy(source, preserved.path().join(name)).unwrap();
    }
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    writer.close().map_err(|(_, error)| error).unwrap();
    std::fs::copy(preserved.path().join("main"), &path).unwrap();
    std::fs::copy(preserved.path().join("wal"), &wal).unwrap();
    std::fs::copy(preserved.path().join("shm"), &shm).unwrap();
    // Damage is injected at the open boundary here: the WAL copy itself stays readable so
    // the test can prove every row travels with it.
    bir_core::db::set_recovery_open_failures_for_test(2);
    bir_core::db::set_recovery_crash_after_step_for_test(Some(1));
    bir_core::db::set_recovery_quick_check_problems_for_test(true);
    assert!(Database::open_or_recreate(&path).is_err());
    bir_core::db::set_recovery_quick_check_problems_for_test(false);
    bir_core::db::set_recovery_open_failures_for_test(0);
    bir_core::db::set_recovery_crash_after_step_for_test(None);
    assert!(
        wal.exists(),
        "the crash test premise: the old WAL is still beside the main path"
    );

    let fresh = Database::open(&path).unwrap();
    let backup = quarantine_copy_in(folder.path());
    let copy = rusqlite::Connection::open(&backup).unwrap();
    let kept: String = copy
        .query_row(
            "SELECT value FROM settings WHERE key = 'quarantine_probe'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, "kept", "the copy did not open with the WAL row");
    let fresh_probe = fresh.get_setting("quarantine_probe").unwrap();
    assert_eq!(
        fresh_probe, None,
        "the fresh database inherited the old commit"
    );
}

#[test]
fn a_quick_check_error_is_not_damage_and_never_quarantines() {
    let _turn = bir_core::db::room_path_test_turn();
    let db_file = damaged_file();
    let before = std::fs::read(db_file.path()).unwrap();
    bir_core::db::set_recovery_quick_check_error_for_test(true);
    let result = Database::open_or_recreate(db_file.path());
    bir_core::db::set_recovery_quick_check_error_for_test(false);
    assert!(
        matches!(
            &result,
            Err(bir_core::db::DbError::Sqlite(rusqlite::Error::InvalidQuery))
        ),
        "the quick_check error itself must reach the user"
    );
    assert_eq!(std::fs::read(db_file.path()).unwrap(), before);
    assert!(!bir_core::db::recovery_notice_present(db_file.path()));
}

#[test]
fn a_newer_version_that_fails_a_normal_query_is_refused_before_damage() {
    let db_file = NamedTempFile::new().unwrap();
    Database::open(db_file.path()).unwrap().close().unwrap();
    let conn = rusqlite::Connection::open(db_file.path()).unwrap();
    conn.pragma_update(None, "user_version", 999i32).unwrap();
    drop(conn);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(db_file.path())
        .unwrap();
    file.seek(SeekFrom::Start(200)).unwrap();
    file.write_all(&[0; 2048]).unwrap();
    drop(file);
    let before = std::fs::read(db_file.path()).unwrap();

    let error = match Database::open_or_recreate(db_file.path()) {
        Ok(_) => panic!("a newer corrupt-query database opened"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("newer version"), "{error}");
    assert!(error.to_string().contains("Update the app"), "{error}");
    assert_eq!(std::fs::read(db_file.path()).unwrap(), before);
    assert!(!bir_core::db::recovery_notice_present(db_file.path()));
}

#[test]
fn an_unreadable_notice_still_blocks_sending() {
    let _turn = bir_core::db::room_path_test_turn();
    let db_file = NamedTempFile::new().unwrap();
    std::fs::write(notice_path(db_file.path()), [0xff, 0xfe, 0xfd]).unwrap();
    assert!(bir_core::db::recovery_notice_present(db_file.path()));
    assert!(bir_core::db::recovery_notice(db_file.path()).is_err());
    bir_core::db::set_open_room_database(Some(db_file.path().to_path_buf()));
    assert!(bir_core::background_cron::submission_paused());
    bir_core::db::set_open_room_database(None);
}

#[test]
fn a_room_path_sees_the_device_notice_left_by_the_legacy_claim() {
    let folder = tempfile::tempdir().unwrap();
    let legacy = folder.path().join("bir_data.db");
    let copy = folder.path().join("bir_data.db.corrupt-1.bak");
    std::fs::write(notice_path(&legacy), copy.display().to_string()).unwrap();
    let room = folder
        .path()
        .join("rooms")
        .join("room-1")
        .join("bir_data.db");
    assert!(bir_core::db::recovery_notice_present(&room));
    assert_eq!(
        bir_core::db::recovery_notice(&room).unwrap(),
        Some(copy.display().to_string())
    );
}
