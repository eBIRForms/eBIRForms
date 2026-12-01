#![cfg(not(feature = "sqlcipher"))]

use std::io::{Seek, SeekFrom, Write};

use bir_core::db::Database;
use tempfile::NamedTempFile;

#[test]
fn open_or_recreate_quarantines_a_damaged_plain_sqlite_db() {
    let db_file = NamedTempFile::new().unwrap();
    {
        let database = Database::open(db_file.path()).expect("create a valid plain database");
        database.close().expect("close the valid database");
    }
    // Keep the SQLite header intact but destroy the schema page after it: this is a damaged plain
    // database, not an encrypted or foreign file that must be left in place.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(db_file.path())
        .expect("open the database for damage");
    file.seek(SeekFrom::Start(100))
        .expect("seek past the database header");
    file.write_all(&[0; 2048]).expect("corrupt the schema page");
    drop(file);

    let (database, backup_path) = Database::open_or_recreate(db_file.path())
        .expect("a damaged plain database is quarantined and recreated");
    let backup_path = backup_path.expect("the damaged file is moved aside");
    assert!(backup_path.exists(), "the backup is kept");
    assert!(db_file.path().exists(), "a replacement database exists");
    assert!(database.list_profiles().is_ok(), "the replacement opens");

    let mut notice = db_file.path().as_os_str().to_os_string();
    notice.push(".recovery-notice");
    assert_eq!(
        std::fs::read_to_string(notice).expect("recovery notice"),
        backup_path.display().to_string(),
        "the shell can name the copy"
    );
}
