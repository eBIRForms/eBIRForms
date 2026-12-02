//! The client-handoff switch (accounts plan C1): whether this device offers
//! taxpayer-client sign-in. The value is one room setting; a room migrated
//! from the legacy help-desk mode defaults on, every other room defaults off.

use bir_core::db::Database;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};

const CLIENT_HANDOFF: &str = "client_handoff";
const CLIENT_HANDOFF_MIGRATED: &str = "client_handoff_migrated";
const ACCESS_MODE: &str = "access_mode";
const OWNER_PIN_REQUIRED: &str = "Changing this needs the owner's PIN.";

fn db_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

fn setting(db: &Database, key: &str) -> Result<Option<String>, HostError> {
    db.get_setting(key).map_err(db_error)
}

/// The switch's effective value: the explicit room setting when present, the
/// legacy help-desk migration default otherwise.
/// Write the switch's initial value once from the legacy access mode. Every
/// database access runs this before its own work, so a later `change_owner`
/// or `change_to_helpdesk` can never be what silently moves the switch.
pub(crate) fn migrate_client_handoff(db: &Database) -> Result<(), HostError> {
    if setting(db, CLIENT_HANDOFF)?.is_some()
        || setting(db, CLIENT_HANDOFF_MIGRATED)?.as_deref() == Some("1")
    {
        return Ok(());
    }
    let enabled = setting(db, ACCESS_MODE)?.as_deref() == Some("helpdesk");
    db.set_setting(CLIENT_HANDOFF, if enabled { "1" } else { "0" })
        .map_err(db_error)?;
    db.set_setting(CLIENT_HANDOFF_MIGRATED, "1")
        .map_err(db_error)?;
    Ok(())
}

/// First launch's mode choice writes the switch explicitly: a help-desk
/// install begins with client sign-in on, a solo install with it off. Later
/// mode changes never touch it.
pub(crate) fn write_client_handoff_at_setup(db: &Database, enabled: bool) -> Result<(), HostError> {
    db.set_setting(CLIENT_HANDOFF, if enabled { "1" } else { "0" })
        .map_err(db_error)?;
    Ok(())
}

pub(crate) fn client_handoff_enabled(db: &Database) -> Result<bool, HostError> {
    // Reads never migrate: absent is off. The migration/write paths opt in explicitly.
    Ok(setting(db, CLIENT_HANDOFF)?.as_deref() == Some("1"))
}

fn client_handoff_state() -> HostResult {
    crate::bir_module::with_reader_ungated(|db| {
        Ok(HostObject::new()
            .field("enabled", client_handoff_enabled(db)?)
            .field(
                "client_active",
                crate::client_session::client_session_active(db),
            )
            .into())
    })
}

/// Write the switch. Package A's owner PIN is the only authority that turns it
/// off: the small interface is `owner_pin_unlocked_for_settings`, fed by its
/// `verify_owner_pin`; no PIN passes through this verb.
fn set_client_handoff(arguments: &HostArguments) -> HostResult {
    let enabled = arguments.boolean(0)?;
    crate::bir_module::with_database(|db| {
        if !crate::owner_lock_module::owner_pin_unlocked_for_settings()? {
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
    /** A taxpayer client scope is active now; never which TIN it is. */
    client_active: boolean;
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
    fn the_switch_migrates_the_legacy_helpdesk_value_once() {
        use_ephemeral_database();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap(),
            "an ordinary room migrates off"
        );
        with_database(|db| db.set_setting(ACCESS_MODE, "helpdesk").map_err(db_error)).unwrap();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap(),
            "the migration does not run twice"
        );

        let legacy = Database::open_ephemeral().unwrap();
        legacy.set_setting(ACCESS_MODE, "helpdesk").unwrap();
        migrate_client_handoff(&legacy).unwrap();
        assert!(
            client_handoff_enabled(&legacy).unwrap(),
            "a legacy help-desk room migrates on"
        );
        legacy.set_setting(ACCESS_MODE, "solo").unwrap();
        migrate_client_handoff(&legacy).unwrap();
        assert!(
            client_handoff_enabled(&legacy).unwrap(),
            "changing away from helpdesk does not flip it back"
        );
        legacy.set_setting(CLIENT_HANDOFF, "0").unwrap();
        assert!(
            !client_handoff_enabled(&legacy).unwrap(),
            "the explicit setting wins"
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
            bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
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
            let claimant = bir_core::legacy_claim::Claimant {
                server_url: "https://api.buwiz.com".into(),
                user_id: user.into(),
                email: None,
                practice: false,
            };
            let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
                .unwrap()
                .start(&claimant);
            crate::session::open_room_in_place_for_test(
                &layout,
                id.clone(),
                user.into(),
                "https://api.buwiz.com".into(),
            )
            .unwrap();
            Self {
                _folder: folder,
                _turn: turn,
            }
        }
    }

    #[cfg(test)]
    impl Drop for OwnerRoom {
        fn drop(&mut self) {
            crate::session::close(crate::session::Reason::SignOut);
            bir_core::db::set_open_room_database(None);
            bir_core::db::set_database_path_override(None);
            bir_core::platform::set_device_dir_override(None);
        }
    }

    #[test]
    fn the_lock_page_can_read_the_switch_while_the_room_is_locked() {
        let _room = OwnerRoom::open("client-handoff-locked-read");
        crate::account_gate::force_locked(|| {
            assert!(
                !to_json(&client_handoff_state().unwrap())["enabled"]
                    .as_bool()
                    .unwrap(),
                "an unmigrated file reads absent as off, even locked"
            );
        });
    }

    #[test]
    fn package_a_owner_pin_unlock_turns_the_switch_off() {
        let _room = OwnerRoom::open("client-handoff-owner");
        with_database(|db| db.set_setting(CLIENT_HANDOFF, "1").map_err(db_error)).unwrap();
        let host = crate::bir_module::module();
        let pin = |value: &str| HostArguments::new(vec![HostValue::Str(value.into())]);
        futures::executor::block_on(host.begin("set_owner_pin", &pin("0817")).unwrap()).unwrap();
        host.call("lock_now", &HostArguments::new(vec![])).unwrap();
        assert!(
            set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).is_err(),
            "a locked owner PIN does not turn it off"
        );
        futures::executor::block_on(host.begin("verify_owner_pin", &pin("0817")).unwrap()).unwrap();
        crate::owner_lock_module::owner_session_finished();
        assert!(
            set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).is_err(),
            "ending the local session forgets the owner unlock"
        );
        futures::executor::block_on(host.begin("verify_owner_pin", &pin("0817")).unwrap()).unwrap();
        set_client_handoff(&HostArguments::new(vec![HostValue::Bool(false)])).unwrap();
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap()
        );
    }

    #[test]
    fn changing_the_switch_is_refused_until_package_a_unlocks_the_owner_pin() {
        use_ephemeral_database();
        for enabled in [false, true] {
            let error = set_client_handoff(&HostArguments::new(vec![HostValue::Bool(enabled)]))
                .unwrap_err();
            assert_eq!(error.message(), OWNER_PIN_REQUIRED);
        }
        assert!(
            !to_json(&client_handoff_state().unwrap())["enabled"]
                .as_bool()
                .unwrap(),
            "the refusals still leave the default off"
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
