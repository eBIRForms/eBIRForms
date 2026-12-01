//! The client-handoff switch (accounts plan C1): whether this device offers
//! taxpayer-client sign-in. The value is one room setting; a room migrated
//! from the legacy help-desk mode defaults on, every other room defaults off.

use bir_core::db::Database;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};

const CLIENT_HANDOFF: &str = "client_handoff";
const ACCESS_MODE: &str = "access_mode";
const OWNER_PIN_REQUIRED: &str = "Turning this off needs the owner's PIN.";

fn db_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

fn setting(db: &Database, key: &str) -> Result<Option<String>, HostError> {
    db.get_setting(key).map_err(db_error)
}

/// The switch's effective value: the explicit room setting when present, the
/// legacy help-desk migration default otherwise.
pub(crate) fn client_handoff_enabled(db: &Database) -> Result<bool, HostError> {
    Ok(match setting(db, CLIENT_HANDOFF)?.as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => setting(db, ACCESS_MODE)?.as_deref() == Some("helpdesk"),
    })
}

fn client_handoff_state() -> HostResult {
    crate::bir_module::with_database(|db| {
        Ok(HostObject::new()
            .field("enabled", client_handoff_enabled(db)?)
            .into())
    })
}

/// Write the switch. Package A's owner PIN is the only authority that turns it
/// off: the small interface is `owner_pin_unlocked_for_settings`, fed by its
/// `verify_owner_pin`; no PIN passes through this verb.
fn set_client_handoff(arguments: &HostArguments) -> HostResult {
    let enabled = arguments.boolean(0)?;
    crate::bir_module::with_database(|db| {
        if !enabled && !crate::owner_lock_module::owner_pin_unlocked_for_settings()? {
            return Err(HostError::new(OWNER_PIN_REQUIRED));
        }
        db.set_setting(CLIENT_HANDOFF, if enabled { "1" } else { "0" })
            .map_err(db_error)?;
        Ok(HostValue::Null)
    })
}

pub(crate) fn register(module: HostModule) -> HostModule {
    module
        .function("client_handoff_state", |_| client_handoff_state())
        .function("set_client_handoff", set_client_handoff)
}

pub(crate) const DECLARATIONS: &str = r#"
export interface ClientHandoffState {
    /** Whether the device offers client sign-in. */
    enabled: boolean;
}
/** Read the client-handoff switch. */
export function client_handoff_state(): ClientHandoffState;
/** Write the client-handoff switch. Turning it off requires that package A's owner PIN check has unlocked this room. */
export function set_client_handoff(enabled: boolean): null;
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bir_module::{to_json, use_ephemeral_database, with_database};

    #[test]
    fn the_switch_defaults_off_and_a_helpdesk_room_defaults_on() {
        use_ephemeral_database();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
        with_database(|db| db.set_setting(ACCESS_MODE, "helpdesk").map_err(db_error)).unwrap();
        assert!(
            to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
        with_database(|db| db.set_setting(CLIENT_HANDOFF, "0").map_err(db_error)).unwrap();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
    }

    #[cfg(test)]
    struct OwnerRoom {
        _folder: tempfile::TempDir,
        _turn: std::sync::MutexGuard<'static, ()>,
    }

    #[cfg(test)]
    impl OwnerRoom {
        fn open(user: &str) -> Self {
            use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
            let turn = crate::open_room::room_test_turn();
            let folder = tempfile::tempdir().unwrap();
            bir_core::rooms::forget_ephemeral_device_store();
            bir_core::db::set_database_path_override(Some(folder.path().join("bir_data.db")));
            let layout = Layout::at(folder.path());
            let id = room_id_for("https://api.buwiz.com", user);
            DeviceStore::open(&layout)
                .unwrap()
                .add_room(&RoomRecord {
                    room_id: id.clone(),
                    origin: "https://api.buwiz.com".into(),
                    user_id: user.into(),
                    email: None,
                    created_at: "2026-11-27T00:00:00+00:00".into(),
                    from_legacy: false,
                })
                .unwrap();
            layout.create_room_dir(&id).unwrap();
            bir_core::db::set_open_room_database(Some(layout.room_database(&id)));
            Self {
                _folder: folder,
                _turn: turn,
            }
        }
    }

    #[cfg(test)]
    impl Drop for OwnerRoom {
        fn drop(&mut self) {
            bir_core::db::set_open_room_database(None);
            bir_core::db::set_database_path_override(None);
        }
    }

    #[test]
    fn package_a_owner_pin_unlock_turns_the_switch_off() {
        let _room = OwnerRoom::open("client-handoff-owner");
        with_database(|db| db.set_setting(CLIENT_HANDOFF, "1").map_err(db_error)).unwrap();
        let owner = crate::owner_lock_module::register(HostModule::new("bir"));
        let pin = |value: &str| HostArguments::new(vec![HostValue::Str(value.into())]);
        futures::executor::block_on(owner.begin("set_owner_pin", &pin("0817")).unwrap()).unwrap();
        owner.call("lock_now", &HostArguments::new(vec![])).unwrap();
        assert!(
            set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).is_err(),
            "a locked owner PIN does not turn it off"
        );
        futures::executor::block_on(owner.begin("verify_owner_pin", &pin("0817")).unwrap())
            .unwrap();
        set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).unwrap();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
    }

    #[test]
    fn turning_the_switch_off_is_refused_until_package_a_unlocks_the_owner_pin() {
        use_ephemeral_database();
        let error =
            set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).unwrap_err();
        assert_eq!(error.message(), OWNER_PIN_REQUIRED);
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap(),
            "the refusal still leaves the default off"
        );
        with_database(|db| db.set_setting(CLIENT_HANDOFF, "1").map_err(db_error)).unwrap();
        let error =
            set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).unwrap_err();
        assert_eq!(error.message(), OWNER_PIN_REQUIRED);
        assert!(
            to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
    }
}
