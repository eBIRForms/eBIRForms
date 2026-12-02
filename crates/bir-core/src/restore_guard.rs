//! The durable room-local guard for a restored database whose queued rows have
//! not yet been made safe. It is a file beside the room database because the
//! guard must survive a process restart even when the restored database itself
//! cannot be opened.

use std::path::{Path, PathBuf};

/// The marker beside `database_path` that blocks sending for that room.
pub fn restored_rows_pending_path(database_path: &Path) -> PathBuf {
    let mut name = database_path.as_os_str().to_os_string();
    name.push(".restored-rows-pending");
    PathBuf::from(name)
}

/// Mark a restored room as unsafe to send from. The write is complete before
/// the marker name exists, so a crash cannot publish a truncated marker.
pub fn mark_restored_rows_pending(database_path: &Path) -> std::io::Result<()> {
    let marker = restored_rows_pending_path(database_path);
    let temp = marker.with_extension(format!("tmp-{}", std::process::id()));
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(b"restored rows pending demotion\n")?;
        file.sync_all()?;
    }
    std::fs::rename(&temp, &marker)?;
    if let Some(parent) = marker.parent()
        && let Ok(folder) = std::fs::File::open(parent)
    {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// Whether this room's restored rows still block sending.
pub fn restored_rows_pending(database_path: &Path) -> bool {
    restored_rows_pending_path(database_path).is_file()
}

/// Clear the guard only after the restored database's demotion committed.
pub fn clear_restored_rows_pending(database_path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(restored_rows_pending_path(database_path)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
