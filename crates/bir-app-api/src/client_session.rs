//! The host's taxpayer sign-in record. A successful taxpayer credential
//! check writes the TIN root here; whether that person is a client is derived
//! from the room's access mode, never from a boolean the frame pushes.

use bir_core::db::Database;
use gpui_shell::{HostArguments, HostError, HostResult, HostValue};

/// The one sentence every create route answers in a client session.
pub const ADD_PROFILE_REFUSED: &str =
    "A client cannot add a tax profile. Sign in as the owner or the help desk admin.";

/// A whole-database restore is never a client operation.
pub const RESTORE_DATABASE_REFUSED: &str =
    "A client cannot restore the whole database. Sign in as the owner or the help desk admin.";

const TAXPAYER_SIGN_IN_ROOT: &str = "taxpayer_sign_in_tin_root";
const ACCESS_MODE: &str = "access_mode";
const ADMIN_TIN_ROOT: &str = "admin_tin_root";

fn db_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

fn setting(db: &Database, key: &str) -> Result<Option<String>, HostError> {
    db.get_setting(key).map_err(db_error)
}

/// Record a successful taxpayer sign-in. The record holds the root only —
/// never a PIN, authenticator code or token.
pub(crate) fn record_taxpayer_sign_in(db: &Database, tin_root: &str) -> Result<(), HostError> {
    db.set_setting(TAXPAYER_SIGN_IN_ROOT, tin_root)
        .map_err(db_error)
}

/// A successful owner/help-desk-admin sign-in replaces any taxpayer record.
pub(crate) fn clear_taxpayer_sign_in(db: &Database) -> Result<(), HostError> {
    db.delete_setting(TAXPAYER_SIGN_IN_ROOT).map_err(db_error)
}

/// The one client-scope decision: `Some(root)` while the sign-in record is a
/// taxpayer client, `None` for the owner or no taxpayer sign-in. Read errors
/// are returned to the caller, whose guard must fail closed.
pub(crate) fn client_scope(db: &Database) -> Result<Option<String>, HostError> {
    let Some(root) = setting(db, TAXPAYER_SIGN_IN_ROOT)? else {
        return Ok(None);
    };
    let mode = setting(db, ACCESS_MODE)?;
    let owner = setting(db, ADMIN_TIN_ROOT)?;
    if mode.as_deref() == Some("solo") && owner.as_deref() == Some(root.as_str()) {
        Ok(None)
    } else {
        Ok(Some(root))
    }
}

/// True while the host's sign-in record is a taxpayer client under this
/// room's access mode. A record it cannot explain stays closed as a client.
pub(crate) fn client_session_active(db: &Database) -> bool {
    matches!(client_scope(db), Ok(Some(_)) | Err(_))
}

/// The same fact for a host on the open database. A read failure fails
/// closed as a client: the agent must never widen its reach when the host
/// cannot explain the sign-in record.
pub fn client_session_active_here() -> bool {
    crate::bir_module::with_account_database(|db| Ok(client_session_active(db))).unwrap_or(true)
}

/// Refuse a write that would add a tax profile in a client session.
pub(crate) fn ensure_profile_creation_allowed(db: &Database) -> Result<(), HostError> {
    if client_session_active(db) {
        Err(HostError::new(ADD_PROFILE_REFUSED))
    } else {
        Ok(())
    }
}

/// Begin the host's taxpayer sign-in record for `tin_root`. The frame calls
/// this only after the host's own credential check or the admin override has
/// succeeded; the record itself is what every write route derives from.
fn begin_taxpayer_session(arguments: &HostArguments) -> HostResult {
    let tin_root = bir_core::tax_profile::parse_tin_root(arguments.string(0)?)
        .map_err(|error| HostError::new(error.to_string()))?;
    crate::bir_module::with_database(|db| {
        if db.get_taxpayer(&tin_root).map_err(db_error)?.is_none() {
            return Err(HostError::new("No taxpayer with that TIN."));
        }
        if let Some(active) = client_scope(db)?
            && active != tin_root
            && !crate::owner_lock_module::owner_pin_unlocked_for_settings()?
        {
            return Err(HostError::new(crate::client_scope::CLIENT_WRITE_REFUSED));
        }
        record_taxpayer_sign_in(db, &tin_root)?;
        Ok(HostValue::Null)
    })
}

/// End the taxpayer sign-in record. Locking never calls this; signing out does.
fn end_taxpayer_session(_arguments: &HostArguments) -> HostResult {
    crate::bir_module::with_database(|db| {
        if crate::owner_lock_module::owner_pin_unlocked_for_settings()? {
            clear_taxpayer_sign_in(db)?;
        }
        crate::owner_lock_module::owner_session_finished();
        Ok(HostValue::Null)
    })
}

pub(crate) fn register(module: gpui_shell::HostModule) -> gpui_shell::HostModule {
    module
        .function("begin_taxpayer_session", begin_taxpayer_session)
        .function("end_taxpayer_session", end_taxpayer_session)
}

pub(crate) const DECLARATIONS: &str = r#"
/** Begin the host's taxpayer sign-in record. Internal frame state; screens never call it. */
export function begin_taxpayer_session(tin_root: string): null;
/** End the host's taxpayer sign-in record. Internal frame state; screens never call it. */
export function end_taxpayer_session(): null;
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_record_is_derived_from_the_access_mode() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).unwrap();
        record_taxpayer_sign_in(&db, "123456788").unwrap();
        assert!(client_session_active(&db), "no mode fails closed");
        drop(db);
        let db = Database::open(file.path()).unwrap();
        assert!(
            client_session_active(&db),
            "a reopened headless database holds the same sign-in record"
        );

        db.set_setting(ACCESS_MODE, "solo").unwrap();
        db.set_setting(ADMIN_TIN_ROOT, "123456788").unwrap();
        assert!(
            !client_session_active(&db),
            "the solo owner is not a client"
        );

        db.set_setting(ADMIN_TIN_ROOT, "987654320").unwrap();
        assert!(client_session_active(&db), "another taxpayer is a client");

        db.set_setting(ACCESS_MODE, "helpdesk").unwrap();
        db.delete_setting(ADMIN_TIN_ROOT).unwrap();
        assert!(
            client_session_active(&db),
            "a help-desk taxpayer is a client"
        );

        clear_taxpayer_sign_in(&db).unwrap();
        assert!(!client_session_active(&db));
    }
}
