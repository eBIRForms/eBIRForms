//! B2's host-enforced room lock, through the real host entry points.

use std::sync::{Arc, Mutex};

use bir_core::db::Database;
use bir_core::profile::TaxpayerType;
use bir_core::tax_profile::{BranchFacts, NewTaxpayer};
use gpui_shell::{HostArguments, HostValue};

use super::*;

const ROOT: &str = "123456788";
const TIN: &str = "12345678800000";
const OTHER_ROOT: &str = "987654321";
const OTHER_TIN: &str = "98765432100000";
const THIRD_ROOT: &str = "555666777";
const THIRD_TIN: &str = "55566677700000";
const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

fn current_code(secret: &str) -> String {
    use totp_rs::{Algorithm, Secret, TOTP};
    let bytes = Secret::Encoded(secret.to_string()).to_bytes().unwrap();
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, None, String::new())
        .unwrap()
        .generate_current()
        .unwrap()
}

struct LegacyRoom {
    _turn: bir_core::db::RoomPathTestTurn,
    folder: tempfile::TempDir,
    handle: Arc<Mutex<Database>>,
}

impl LegacyRoom {
    fn open() -> Self {
        let turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let (handle, _) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "lock-test".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        crate::account_gate::set_unlocked(true);
        Self {
            _turn: turn,
            folder,
            handle,
        }
    }
}

impl Drop for LegacyRoom {
    fn drop(&mut self) {
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }
}

/// These tests exercise the process-wide room state. Run each in a child process so it cannot
/// lock or scope the unrelated thread-local databases of the other unit tests.
fn isolated(name: &str, body: impl FnOnce()) {
    const CHILD: &str = "BIR_LOCK_TEST_CHILD";
    if bir_core::test_env::var_os(CHILD).is_some_and(|running| running == name) {
        body();
        return;
    }
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    bir_core::test_env::strip_inherited(&mut command);
    let status = command
        .args([
            "--exact",
            &format!("bir_module::lock_tests::{name}"),
            "--nocapture",
        ])
        .env(CHILD, name)
        .env("EBIR_TEST_ENV", "1")
        .env("BIR_AUTH_BYPASS", "1")
        .env("BUWIZ_NO_KEYCHAIN", "1")
        .env("BIR_SFTP_DRY_RUN", "1")
        .env_remove("BIR_SFTP_LIVE")
        .env_remove("BIR_DEVICE_DIR")
        .env_remove("BIR_DATABASE_PATH")
        .status()
        .unwrap();
    assert!(status.success(), "{name}: the child failed");
}

fn args(values: Vec<HostValue>) -> HostArguments {
    HostArguments::new(values)
}

fn text(value: &str) -> HostValue {
    HostValue::Str(value.into())
}

fn lock_now() -> bool {
    crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"))
        .call("lock_now", &HostArguments::new(vec![]))
        .unwrap()
        == HostValue::Bool(true)
}

fn owner_async(name: &str, pin: &str) -> HostResult {
    let module = crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"));
    futures::executor::block_on(module.begin(name, &args(vec![text(pin)]))?)
}

fn owner_state() -> serde_json::Value {
    crate::bir_module::to_json(
        &crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"))
            .call("owner_lock_state", &HostArguments::new(vec![]))
            .unwrap(),
    )
}

fn create_taxpayer(root: &str, name: &str) {
    with_database(|db| {
        db.create_taxpayer(NewTaxpayer {
            tin_root: root.into(),
            name: name.into(),
            taxpayer_type: TaxpayerType::Corporation,
            birth_date: None,
            head_office: BranchFacts {
                rdo_code: "040".into(),
                registered_address: "1 Example Street, Pasig".into(),
                zip_code: "1600".into(),
                phone: String::new(),
                email: String::new(),
            },
        })
        .map_err(|error| HostError::new(error.to_string()))?;
        Ok(())
    })
    .unwrap();
}

/// A solo legacy room whose owner PIN is configured. It starts locked: only a host check may open it.
fn locked_legacy_room() -> LegacyRoom {
    let room = LegacyRoom::open();
    create_taxpayer(ROOT, "Example Trading Corp");
    setup_solo(&args(vec![text(ROOT)])).unwrap();
    set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).unwrap();
    assert!(lock_now(), "the room has its owner PIN configured");
    room
}

/// A signed-in account room whose room file has the old filing-file PIN but no owner-PIN row yet.
fn locked_account_room_with_filing_pin() -> LegacyRoom {
    let room = LegacyRoom::open();
    create_taxpayer(ROOT, "Example Trading Corp");
    setup_solo(&args(vec![text(ROOT)])).unwrap();
    set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).unwrap();
    let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
    let id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
    bir_core::rooms::DeviceStore::open(&layout)
        .unwrap()
        .add_room(&bir_core::rooms::RoomRecord {
            room_id: id.clone(),
            origin: "https://api.buwiz.test".into(),
            user_id: "lock-test".into(),
            email: None,
            created_at: "2026-12-01T00:00:00+00:00".into(),
            from_legacy: true,
            practice: false,
        })
        .unwrap();
    layout.create_room_dir(&id).unwrap();
    crate::session::set_open_room_id_for_test(Some(id.clone()));
    bir_core::db::set_open_room_database(Some(layout.room_database(&id)));
    assert!(lock_now(), "the filing-file PIN guards the account room");
    room
}

/// A rooms-mode account room in the ordinary Open phase, with a real owner PIN in device.db.
fn open_account_room_with_owner_pin() -> LegacyRoom {
    let turn = crate::open_room::room_test_turn();
    let folder = tempfile::tempdir().unwrap();
    bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
    let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
    std::fs::create_dir_all(layout.device_dir()).unwrap();
    let id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
    bir_core::rooms::DeviceStore::open(&layout)
        .unwrap()
        .add_room(&bir_core::rooms::RoomRecord {
            room_id: id.clone(),
            origin: "https://api.buwiz.test".into(),
            user_id: "lock-test".into(),
            email: None,
            created_at: "2026-12-01T00:00:00+00:00".into(),
            from_legacy: false,
            practice: false,
        })
        .unwrap();
    layout.create_room_dir(&id).unwrap();
    let claimant = bir_core::legacy_claim::Claimant {
        server_url: "https://api.buwiz.test".into(),
        user_id: "lock-test".into(),
        email: None,
        practice: false,
    };
    let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
        .unwrap()
        .start(&claimant);
    let (handle, _) = crate::session::open_room_in_place_for_test(
        &layout,
        id,
        "lock-test".into(),
        "https://api.buwiz.test".into(),
    )
    .unwrap();
    crate::account_gate::set_unlocked(true);
    let room = LegacyRoom {
        _turn: turn,
        folder,
        handle,
    };
    owner_async("set_owner_pin", "0817").unwrap();
    assert!(crate::account_gate::room_unlocked());
    room
}

fn handoff_on() {
    with_database(|db| {
        db.set_setting("client_handoff", "1").map_err(db_error)?;
        Ok(())
    })
    .unwrap();
}

fn stored_pin_hash(room: &LegacyRoom, root: &str) -> Option<String> {
    let guard = bir_core::lock_timing::lock(&room.handle).unwrap();
    taxpayer_credentials(&guard, root).unwrap().pin_hash
}

fn plant_first_pin_proof_required(room_id: &bir_core::rooms::RoomId, folder: &std::path::Path) {
    let record = bir_core::legacy_claim::Record {
        room: Some(room_id.as_str().to_owned()),
        unlocked_by: Some(bir_core::legacy_claim::UnlockedBy::Authenticator),
        step: bir_core::legacy_claim::Step::Fixed,
        ..Default::default()
    };
    let conn =
        rusqlite::Connection::open(bir_core::rooms::Layout::at(folder.to_path_buf()).device_db())
            .unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO migration (key, value) VALUES ('legacy', ?1)",
        [serde_json::to_string(&record).unwrap()],
    )
    .unwrap();
}

fn delete_owner_pin(folder: &std::path::Path) {
    let conn =
        rusqlite::Connection::open(bir_core::rooms::Layout::at(folder.to_path_buf()).device_db())
            .unwrap();
    conn.execute("DELETE FROM owner_lock", []).unwrap();
}

fn client_pin_write(tin: &str, pin: HostValue, owner_pin: &str) -> HostResult {
    futures::executor::block_on(set_client_pin(&args(vec![
        text(tin),
        pin,
        text(owner_pin),
    ]))?)
}

fn mark_account_room(room: &LegacyRoom) {
    let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
    let id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
    bir_core::rooms::DeviceStore::open(&layout)
        .unwrap()
        .add_room(&bir_core::rooms::RoomRecord {
            room_id: id.clone(),
            origin: "https://api.buwiz.test".into(),
            user_id: "lock-test".into(),
            email: None,
            created_at: "2026-12-01T00:00:00+00:00".into(),
            from_legacy: true,
            practice: false,
        })
        .unwrap();
    layout.create_room_dir(&id).unwrap();
    crate::session::set_open_room_id_for_test(Some(id.clone()));
    bir_core::db::set_open_room_database(Some(layout.room_database(&id)));
}

fn current_totp(secret: &str) -> String {
    use totp_rs::{Algorithm, Secret, TOTP};
    let bytes = Secret::Encoded(secret.to_string()).to_bytes().unwrap();
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, None, String::new())
        .unwrap()
        .generate_current()
        .unwrap()
}

fn locked<T>(result: Result<T, HostError>, way: &str) {
    let Err(error) = result else {
        panic!("{way}: the locked room answered");
    };
    assert_eq!(
        error.message(),
        crate::account_gate::LOCKED_MESSAGE,
        "{way}"
    );
}

#[test]
fn set_client_pin_sets_changes_and_removes_the_pin_through_the_owner_gate() {
    isolated(
        "set_client_pin_sets_changes_and_removes_the_pin_through_the_owner_gate",
        || {
            let _room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            create_taxpayer(THIRD_ROOT, "Third Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            handoff_on();

            assert_eq!(
                client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap(),
                HostValue::Bool(true)
            );
            let stored = with_database(|db| Ok(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash))
                .unwrap()
                .unwrap();
            assert!(stored.starts_with("$argon2id$"), "{stored}");
            assert!(lock_now());
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(true),
                "the PIN written through the screens' verb signs the client in"
            );
            for tin in [OTHER_TIN, TIN, THIRD_TIN] {
                let refused = client_pin_write(tin, text("9999"), "0817").unwrap_err();
                assert_eq!(refused.message(), crate::client_scope::CLIENT_WRITE_REFUSED);
            }
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );

            assert_eq!(
                client_pin_write(OTHER_TIN, text("1357"), "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert!(lock_now());
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(false),
                "the replaced PIN no longer opens"
            );
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("1357")])).unwrap(),
                HostValue::Bool(true),
                "the replacement opens"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );

            assert_eq!(
                client_pin_write(OTHER_TIN, HostValue::Null, "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert!(
                with_database(|db| Ok(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_none()))
                    .unwrap()
            );
            assert!(lock_now());
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("1357")])).unwrap(),
                HostValue::Bool(false),
                "a removed PIN no longer opens"
            );
        },
    );
}

#[test]
fn set_client_pin_refuses_wrong_owner_handoff_off_owner_profile_and_a_locked_room() {
    isolated(
        "set_client_pin_refuses_wrong_owner_handoff_off_owner_profile_and_a_locked_room",
        || {
            let _room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();

            let off = client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap_err();
            assert!(
                off.message().contains("Turn client sign-in on"),
                "{}",
                off.message()
            );
            handoff_on();
            assert_eq!(
                client_pin_write(OTHER_TIN, text("2468"), "9999").unwrap(),
                HostValue::Bool(false),
                "a wrong owner PIN writes nothing"
            );
            assert!(
                with_database(|db| Ok(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_none()))
                    .unwrap()
            );
            assert!(
                client_pin_write(TIN, text("2468"), "0817").is_err(),
                "the solo owner's own profile is refused"
            );
            assert!(
                client_pin_write("123", text("2468"), "0817").is_err(),
                "a malformed TIN is refused"
            );
            assert!(
                client_pin_write("11122233300000", text("2468"), "0817").is_err(),
                "a TIN outside the room is refused"
            );
            assert!(
                client_pin_write(OTHER_TIN, text("0817"), "0817").is_err(),
                "the client PIN cannot equal the owner PIN"
            );
            assert!(lock_now());
            assert!(
                set_client_pin(&args(vec![text(OTHER_TIN), text("2468"), text("0817")])).is_err(),
                "a locked room refuses before the write starts"
            );
        },
    );
}

#[test]
fn set_client_pin_refuses_reset_first_pin_non_open_no_owner_pin_and_reserved_states() {
    isolated(
        "set_client_pin_refuses_reset_first_pin_non_open_no_owner_pin_and_reserved_states",
        || {
            let room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            handoff_on();
            assert_eq!(
                client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap(),
                HostValue::Bool(true)
            );
            let stored = stored_pin_hash(&room, OTHER_ROOT);
            assert!(stored.is_some());

            crate::owner_lock_module::record_pin_reset_proof();
            assert!(
                client_pin_write(OTHER_TIN, text("9999"), "0817").is_err(),
                "a reset waiting to be finished refuses"
            );
            assert_eq!(stored_pin_hash(&room, OTHER_ROOT), stored);
            crate::account_gate::lock_room_unlocked();

            crate::session::force_opening_phase_for_test();
            assert!(
                client_pin_write(OTHER_TIN, text("9999"), "0817").is_err(),
                "a room that is still opening refuses"
            );
            assert_eq!(stored_pin_hash(&room, OTHER_ROOT), stored);
        },
    );
}

#[test]
fn set_client_pin_refuses_first_pin_proof_no_owner_pin_and_the_reserved_root() {
    isolated(
        "set_client_pin_refuses_first_pin_proof_no_owner_pin_and_the_reserved_root",
        || {
            let room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            handoff_on();
            let room_id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
            delete_owner_pin(room.folder.path());
            let refused = client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap_err();
            assert_eq!(
                refused.message(),
                "No PIN is set for this account on this device."
            );
            assert!(stored_pin_hash(&room, OTHER_ROOT).is_none());
            owner_async("set_owner_pin", "0817").unwrap();
            plant_first_pin_proof_required(&room_id, room.folder.path());
            delete_owner_pin(room.folder.path());
            let refused = client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap_err();
            assert!(
                refused.message().contains("Set the owner PIN"),
                "{}",
                refused.message()
            );
            assert!(stored_pin_hash(&room, OTHER_ROOT).is_none());

            rusqlite::Connection::open(
                bir_core::rooms::Layout::at(room.folder.path().to_path_buf())
                    .room_database(&room_id),
            )
            .unwrap()
            .execute(
                "UPDATE profiles SET tin = '00000000000000' WHERE tin = ?1",
                [OTHER_TIN],
            )
            .unwrap();
            crate::owner_lock_module::prove_first_pin(&room_id);
            owner_async("set_owner_pin", "0817").unwrap();
            assert!(
                client_pin_write("00000000000000", text("2468"), "0817").is_err(),
                "the reserved help-desk root refuses"
            );
        },
    );
}

#[test]
fn client_pin_write_refusals_leave_the_hash_and_attempt_count_untouched() {
    isolated(
        "client_pin_write_refusals_leave_the_hash_and_attempt_count_untouched",
        || {
            let room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            handoff_on();
            with_database(|db| {
                db.set_setting("client_handoff", "0").map_err(db_error)?;
                let refused = db
                    .write_client_pin_hash_for_profile(OTHER_TIN, Some("planted"), || true)
                    .expect_err("hand-off off inside the write refuses");
                assert!(refused.to_string().contains("Turn client sign-in on"));
                assert!(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_none());
                db.set_setting("client_handoff", "1").map_err(db_error)?;
                let refused = db
                    .write_client_pin_hash_for_profile(OTHER_TIN, Some("planted"), || false)
                    .expect_err("a stale generation refuses");
                assert!(refused.to_string().contains("locked before the client PIN"));
                assert!(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_none());
                Ok(())
            })
            .unwrap();

            let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
            let room_id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
            let key = bir_core::owner_lock::AttemptKey::client(Some(&room_id), OTHER_ROOT);
            let store = bir_core::rooms::DeviceStore::open(&layout).unwrap();
            let now = bir_core::boot_clock::read();
            let pending = match store.begin_try(&key, &now).unwrap() {
                bir_core::owner_lock::Begun::Ready(pending) => pending,
                bir_core::owner_lock::Begun::Waiting(_) => panic!("unexpected wait"),
            };
            store
                .settle_try(&pending, bir_core::owner_lock::TryOutcome::Missed)
                .unwrap();
            let before = store.attempts(&key).unwrap();

            crate::session::force_opening_phase_for_test();
            assert!(client_pin_write(OTHER_TIN, text("2468"), "0817").is_err());
            assert!(stored_pin_hash(&room, OTHER_ROOT).is_none());
            assert_eq!(store.attempts(&key).unwrap(), before);
        },
    );
}

#[test]
fn pin_sign_in_keeps_the_retired_solo_credential_rule() {
    isolated("pin_sign_in_keeps_the_retired_solo_credential_rule", || {
        let _room = open_account_room_with_owner_pin();
        create_taxpayer(ROOT, "Example Trading Corp");
        setup_solo(&args(vec![text(ROOT)])).unwrap();
        set_taxpayer_pin(&args(vec![text(ROOT), text("2468")])).unwrap();
        for handoff in ["0", "1"] {
            if !crate::account_gate::room_unlocked() {
                owner_async("verify_owner_pin", "0817").unwrap();
            }
            with_database(|db| db.set_setting("client_handoff", handoff).map_err(db_error))
                .unwrap();
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(ROOT), text("2468")])).unwrap(),
                HostValue::Bool(false)
            );
            assert!(!crate::account_gate::room_unlocked());
            with_lock_database(|db| {
                assert_eq!(setting(db, "taxpayer_sign_in_tin_root")?, None);
                Ok(())
            })
            .unwrap();
        }
    });
}

#[test]
fn authenticator_sign_in_follows_the_retired_solo_credential_rule() {
    isolated(
        "authenticator_sign_in_follows_the_retired_solo_credential_rule",
        || {
            let _room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            with_database(|db| {
                db.set_taxpayer_totp_secret(ROOT, Some(SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_taxpayer_totp_secret(OTHER_ROOT, Some(SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();

            for handoff in ["0", "1"] {
                if !crate::account_gate::room_unlocked() {
                    owner_async("verify_owner_pin", "0817").unwrap();
                }
                with_database(|db| db.set_setting("client_handoff", handoff).map_err(db_error))
                    .unwrap();
                crate::account_gate::lock_room_unlocked();
                assert_eq!(
                    sign_in_taxpayer_totp(&args(vec![text(ROOT), text(&current_code(SECRET))]))
                        .unwrap(),
                    HostValue::Bool(false),
                    "the retired solo credential never signs in"
                );
                assert!(!crate::account_gate::room_unlocked());
                with_lock_database(|db| {
                    assert_eq!(setting(db, "taxpayer_sign_in_tin_root")?, None);
                    Ok(())
                })
                .unwrap();
            }

            assert_eq!(
                sign_in_taxpayer_totp(&args(vec![text(OTHER_ROOT), text(&current_code(SECRET))]))
                    .unwrap(),
                HostValue::Bool(true),
                "a client's own authenticator still signs in"
            );
            assert!(crate::account_gate::room_unlocked());
            assert_eq!(
                crate::account_gate::client_scope().unwrap().as_deref(),
                Some(OTHER_ROOT)
            );
        },
    );
}

#[test]
fn authenticator_sign_in_without_an_owner_pin_is_unchanged() {
    isolated(
        "authenticator_sign_in_without_an_owner_pin_is_unchanged",
        || {
            let room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            with_database(|db| {
                db.set_taxpayer_totp_secret(ROOT, Some(SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            delete_owner_pin(room.folder.path());
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                sign_in_taxpayer_totp(&args(vec![text(ROOT), text(&current_code(SECRET))]))
                    .unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::account_gate::room_unlocked());
        },
    );
}

#[test]
fn client_pin_write_clears_branch_copies_and_the_client_record() {
    isolated(
        "client_pin_write_clears_branch_copies_and_the_client_record",
        || {
            let room = open_account_room_with_owner_pin();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            handoff_on();
            with_database(|db| {
                let mut profile = db.get_profile(OTHER_TIN).map_err(db_error)?.unwrap();
                profile.profile_pin_hash = Some("stale-branch-copy".into());
                db.save_profile(profile).map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
            let room_id = bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test");
            let key = bir_core::owner_lock::AttemptKey::client(Some(&room_id), OTHER_ROOT);
            let store = bir_core::rooms::DeviceStore::open(&layout).unwrap();
            let now = bir_core::boot_clock::read();
            for _ in 0..6 {
                let pending = match store.begin_try(&key, &now).unwrap() {
                    bir_core::owner_lock::Begun::Ready(pending) => pending,
                    bir_core::owner_lock::Begun::Waiting(_) => panic!("unexpected wait"),
                };
                store
                    .settle_try(&pending, bir_core::owner_lock::TryOutcome::Missed)
                    .unwrap();
            }
            assert!(store.attempts(&key).unwrap().failures > 0);

            assert_eq!(
                client_pin_write(OTHER_TIN, text("2468"), "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert_eq!(store.attempts(&key).unwrap().failures, 0);
            with_database(|db| {
                assert!(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_some());
                let profile = db.get_profile(OTHER_TIN).map_err(db_error)?.unwrap();
                assert_eq!(profile.profile_pin_hash, None);

                // The exported verb refuses a live client scope before it reaches here. The transactional
                // write itself is tested directly for the narrower race it closes: a record naming this
                // same root that appears after the gate is removed with the PIN write, never left behind.
                crate::client_session::record_taxpayer_sign_in(db, OTHER_ROOT)?;
                db.write_client_pin_hash_for_profile(OTHER_TIN, None, || true)
                    .map_err(db_error)?;
                assert_eq!(crate::client_session::client_scope(db)?, None);
                assert!(taxpayer_credentials(db, OTHER_ROOT)?.pin_hash.is_none());
                Ok(())
            })
            .unwrap();
        },
    );
}

#[test]
fn a_locked_legacy_room_refuses_every_filing_path_until_the_admin_check() {
    isolated(
        "a_locked_legacy_room_refuses_every_filing_path_until_the_admin_check",
        || {
            let room = locked_legacy_room();
            assert!(!crate::account_gate::room_unlocked());

            locked(list_profiles(), "bir list_profiles");
            locked(database_handle(), "database_handle");
            locked(with_database(|_| Ok(())), "with_database");
            locked(with_reader(|_| Ok(())), "with_reader");
            locked(
                crate::tax_profile_module::register(gpui_shell::HostModule::new("tax"))
                    .call("list_taxpayers", &HostArguments::new(vec![])),
                "tax_profile list_taxpayers",
            );
            locked(
                crate::dashboard_module::register(gpui_shell::HostModule::new("dash"))
                    .call("list_returns", &args(vec![text("all")])),
                "dashboard list_returns",
            );
            locked(
                crate::legacy_import_module::register(gpui_shell::HostModule::new("legacy"))
                    .call("list_legacy_filed_returns", &args(vec![text(TIN)])),
                "legacy list_legacy_filed_returns",
            );
            let export = room.folder.path().join("locked-export.zip");
            locked(export_profile_to(TIN, Some("0817"), &export), "export");
            assert!(!export.exists(), "the locked export wrote nothing");
            let scan_target = room.folder.path().join("scan-target");
            std::fs::create_dir(&scan_target).unwrap();
            locked(
                crate::legacy_import_module::scan_folder(&scan_target),
                "legacy import scan",
            );

            // The lock page itself still answers while the room is locked.
            assert!(auth_state().is_ok(), "auth_state reads the lock page state");
            assert_eq!(
                taxpayer_auth(&args(vec![text(ROOT)]))
                    .unwrap_err()
                    .message(),
                crate::account_gate::LOCKED_MESSAGE,
                "per-TIN credential facts do not answer while locked"
            );
            assert_eq!(
                verify_admin_pin(&args(vec![text("0000")])).unwrap(),
                HostValue::Bool(false),
                "a wrong PIN is an answer, not a lock refusal"
            );
            assert!(!crate::account_gate::room_unlocked());

            assert_eq!(
                verify_admin_pin(&args(vec![text("0817")])).unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::account_gate::room_unlocked());

            // Positive control: the same paths answer after the host-checked unlock.
            assert!(list_profiles().is_ok());
            assert!(database_handle().is_ok());
            assert!(with_database(|_| Ok(())).is_ok());
            assert!(with_reader(|_| Ok(())).is_ok());
            assert!(
                crate::tax_profile_module::register(gpui_shell::HostModule::new("tax"))
                    .call("list_taxpayers", &HostArguments::new(vec![]))
                    .is_ok()
            );
            assert!(
                crate::dashboard_module::register(gpui_shell::HostModule::new("dash"))
                    .call("list_returns", &args(vec![text("all")]))
                    .is_ok()
            );
            assert!(
                crate::legacy_import_module::register(gpui_shell::HostModule::new("legacy"))
                    .call("list_legacy_filed_returns", &args(vec![text(TIN)]))
                    .is_ok()
            );
            let export = room.folder.path().join("export.zip");
            export_profile_to(TIN, Some("0817"), &export).unwrap();
            assert!(export.exists());
            assert!(crate::legacy_import_module::scan_folder(&scan_target).is_ok());
            drop(room.handle.clone());
        },
    );
}

#[test]
fn a_room_with_no_lock_configured_opens_for_setup_and_solo_without_a_pin() {
    isolated(
        "a_room_with_no_lock_configured_opens_for_setup_and_solo_without_a_pin",
        || {
            let room = LegacyRoom::open();
            crate::account_gate::lock_room_unlocked();

            // Every new install and the store-review account have no access mode yet: Setup still works.
            assert!(
                with_database(|_| Ok(())).is_ok(),
                "a room with no lock is opened by the host"
            );
            create_taxpayer(ROOT, "Example Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();

            // A solo install whose admin has no PIN or authenticator has nothing to unlock with.
            crate::account_gate::lock_room_unlocked();
            assert!(list_profiles().is_ok());
            assert!(with_reader(|_| Ok(())).is_ok());
            drop(room);
        },
    );
}

#[test]
fn a_client_pin_unlocks_only_that_taxpayers_scope() {
    isolated("a_client_pin_unlocks_only_that_taxpayers_scope", || {
        let room = LegacyRoom::open();
        create_taxpayer(ROOT, "Example Trading Corp");
        create_taxpayer(OTHER_ROOT, "Other Trading Corp");
        setup_solo(&args(vec![text(ROOT)])).unwrap();
        set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).unwrap();
        set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
        crate::account_gate::lock_room_unlocked();

        assert_eq!(
            verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
            HostValue::Bool(true)
        );
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some(OTHER_ROOT)
        );
        assert!(list_profiles().is_ok(), "the host check opens the room");

        let own = room.folder.path().join("own.zip");
        export_profile_to(OTHER_TIN, Some("2468"), &own).unwrap();
        let other = room.folder.path().join("other.zip");
        assert!(
            export_profile(&args(vec![text(TIN), text("0817")])).is_err(),
            "the client cannot export outside the signed-in taxpayer"
        );
        assert!(!other.exists());
        assert!(
            crate::legacy_import_module::scan_folder(room.folder.path()).is_err(),
            "the client cannot run a computer-wide import"
        );
        assert!(
            set_admin_pin(&args(vec![text("9999")])).is_err(),
            "the client cannot change Settings"
        );
    });
}

#[test]
fn a_filing_file_pin_is_demanded_and_adopted_as_the_owner_pin() {
    isolated(
        "a_filing_file_pin_is_demanded_and_adopted_as_the_owner_pin",
        || {
            let _room = locked_account_room_with_filing_pin();
            assert_eq!(owner_state()["has_pin"], true);
            let stored = filing_admin_pin_hash().unwrap().unwrap();
            assert!(
                bir_core::pin::check(&stored, "0817").unwrap().matched(),
                "positive control: the stored filing PIN really is 0817"
            );
            assert!(
                owner_async("set_owner_pin", "9999").is_err(),
                "Set PIN must not bypass the filing file's PIN"
            );
            assert!(
                list_profiles().is_err() && with_database(|_| Ok(())).is_err(),
                "nothing answers a room verb while the owner lock is up"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true),
                "the filing file's own PIN opens the room once"
            );
            let adopted = owner_state();
            assert_eq!(adopted["has_pin"], true);
            assert!(
                adopted["set_at"].is_string(),
                "the typed PIN became the owner PIN"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "9999").unwrap(),
                HostValue::Bool(false),
                "the arbitrary Set PIN was never written"
            );
        },
    );
}

#[test]
fn a_client_cannot_set_the_root_pin_or_read_the_unscoped_profile_list() {
    isolated(
        "a_client_cannot_set_the_root_pin_or_read_the_unscoped_profile_list",
        || {
            let _room = LegacyRoom::open();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).unwrap();
            set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(true)
            );
            assert!(
                set_taxpayer_pin(&args(vec![text(ROOT), text("9999")])).is_err(),
                "the client must not set the root PIN"
            );
            assert!(
                verify_admin_pin(&args(vec![text("0817")])).is_err(),
                "the client cannot clear its scope through the admin override"
            );
            assert!(
                verify_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).is_err(),
                "the client cannot switch to the root taxpayer"
            );
            assert!(
                set_taxpayer_pin(&args(vec![text(ROOT), HostValue::Null])).is_err(),
                "the client must not clear the root PIN"
            );
            let profiles = list_profiles().unwrap();
            assert_eq!(
                crate::bir_module::to_json(&profiles)
                    .as_array()
                    .unwrap()
                    .len(),
                1,
                "a client sees only its own scoped profile"
            );
            assert!(
                set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("1357")])).is_ok(),
                "the client may change its own PIN"
            );
        },
    );
}

#[test]
fn lock_now_clears_the_process_unlock_before_a_store_error() {
    isolated(
        "lock_now_clears_the_process_unlock_before_a_store_error",
        || {
            let room = locked_legacy_room();
            assert_eq!(
                verify_admin_pin(&args(vec![text("0817")])).unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::account_gate::room_unlocked());
            let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
            let damaged = room.folder.path().join("damaged-device.db");
            std::fs::write(&damaged, b"not a sqlite store").unwrap();
            bir_core::rooms::release_held_device_store(&layout);
            std::fs::rename(damaged, layout.device_db()).unwrap();
            let _ = crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"))
                .call("lock_now", &HostArguments::new(vec![]));
            assert!(
                !crate::account_gate::room_unlocked(),
                "even when the lock store read fails, the process is locked"
            );
        },
    );
}

#[test]
fn owner_pin_unlocked_for_settings_turns_false_on_lock_and_sign_out() {
    isolated(
        "owner_pin_unlocked_for_settings_turns_false_on_lock_and_sign_out",
        || {
            let _room = locked_account_room_with_filing_pin();
            assert!(
                !crate::owner_lock_module::owner_pin_unlocked_for_settings().unwrap(),
                "the lock starts closed"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::owner_lock_module::owner_pin_unlocked_for_settings().unwrap());
            assert!(lock_now());
            assert!(
                !crate::owner_lock_module::owner_pin_unlocked_for_settings().unwrap(),
                "lock turns the seam false"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::owner_lock_module::owner_pin_unlocked_for_settings().unwrap());
            crate::account_gate::set_unlocked(false);
            assert!(
                !crate::owner_lock_module::owner_pin_unlocked_for_settings().unwrap(),
                "sign-out turns the seam false"
            );
        },
    );
}

#[test]
fn wrong_admin_pins_are_counted_in_the_device_store() {
    isolated("wrong_admin_pins_are_counted_in_the_device_store", || {
        let room = locked_legacy_room();
        for _ in 0..5 {
            assert_eq!(
                verify_admin_pin(&args(vec![text("0000")])).unwrap(),
                HostValue::Bool(false)
            );
        }
        assert!(verify_admin_pin(&args(vec![text("0000")])).is_err());
        let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
        let store = bir_core::rooms::DeviceStore::open(&layout).unwrap();
        let row = store
            .attempts(&bir_core::owner_lock::AttemptKey::admin(None))
            .unwrap();
        assert_eq!(row.failures, 6);
        assert!(row.wait_secs >= 60, "the lock-out time is persisted");
    });
}

/// A verified device-owner proof is the one owner-proof way back from a taxpayer client
/// session: it returns the device owner by ending that client's scope. It never returns a
/// different taxpayer, and neither proof verb is refused as a client write.
#[test]
fn device_owner_proofs_may_only_return_the_owner_from_a_client_session() {
    isolated(
        "device_owner_proofs_may_only_return_the_owner_from_a_client_session",
        || {
            struct DeviceOwnerYes;
            impl crate::hooks::Hooks for DeviceOwnerYes {
                fn biometric_check(&self) -> crate::hooks::BiometricCheck {
                    crate::hooks::BiometricCheck {
                        kind: crate::hooks::BiometricKind::WindowsHello,
                        apple_domain_state: None,
                    }
                }

                fn prove_biometric(
                    &self,
                    _reason: &str,
                    _window_title: &str,
                ) -> crate::hooks::OwnerProofResult {
                    crate::hooks::OwnerProofResult::Verified
                }

                fn prove_device_owner(
                    &self,
                    _reason: &str,
                    _window_title: &str,
                ) -> crate::hooks::OwnerProofResult {
                    crate::hooks::OwnerProofResult::Verified
                }
            }
            assert!(crate::hooks::install_hooks(DeviceOwnerYes));

            let room = LegacyRoom::open();
            create_taxpayer(ROOT, "Example Trading Corp");
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            mark_account_room(&room);
            owner_async("set_owner_pin", "0817").unwrap();
            let owner_module =
                crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"));
            futures::executor::block_on(
                owner_module
                    .begin("set_owner_biometrics", &args(vec![HostValue::Bool(true)]))
                    .unwrap(),
            )
            .unwrap();
            set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
            assert!(lock_now());
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(true)
            );
            assert_eq!(
                crate::account_gate::client_scope().unwrap().as_deref(),
                Some(OTHER_ROOT),
                "the taxpayer PIN enters only that taxpayer's client scope"
            );

            let host = module();
            let answer = futures::executor::block_on(
                host.begin("prove_device_owner", &args(vec![])).unwrap(),
            )
            .unwrap();
            assert_eq!(to_json(&answer)["proof"], "verified");
            assert_eq!(
                crate::account_gate::client_scope().unwrap(),
                None,
                "the verified device-owner proof returns the device owner, not the client"
            );

            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(true)
            );
            assert_eq!(
                crate::account_gate::client_scope().unwrap().as_deref(),
                Some(OTHER_ROOT)
            );
            let answer = futures::executor::block_on(
                host.begin("unlock_owner_biometric", &args(vec![])).unwrap(),
            )
            .unwrap();
            assert_eq!(to_json(&answer)["proof"], "verified");
            assert_eq!(
                crate::account_gate::client_scope().unwrap(),
                None,
                "the verified biometric proof returns the device owner, not the client"
            );
        },
    );
}

#[test]
fn taxpayer_auth_refuses_per_tin_answers_while_the_room_is_locked() {
    isolated(
        "taxpayer_auth_refuses_per_tin_answers_while_the_room_is_locked",
        || {
            let _room = locked_account_room_with_filing_pin();
            assert_eq!(
                taxpayer_auth(&args(vec![text(ROOT)]))
                    .unwrap_err()
                    .message(),
                crate::account_gate::LOCKED_MESSAGE
            );
        },
    );
}

#[test]
fn recovery_key_and_mac_login_each_unlock_through_the_real_verbs() {
    isolated(
        "recovery_key_and_mac_login_each_unlock_through_the_real_verbs",
        || {
            struct OsYes;
            impl crate::hooks::Hooks for OsYes {
                fn os_authenticate(&self, _reason: &str) -> bool {
                    true
                }
            }
            crate::hooks::install_hooks(OsYes);

            let room = LegacyRoom::open();
            create_taxpayer(ROOT, "Example Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).unwrap();
            let recovery_key =
                crate::bir_module::to_json(&create_recovery_key().unwrap())["recovery_key"]
                    .as_str()
                    .unwrap()
                    .to_owned();
            assert!(lock_now());
            locked(with_database(|_| Ok(())), "locked before recovery");

            assert_eq!(
                use_recovery_key(&args(vec![text("not-the-key")])).unwrap(),
                HostValue::Bool(false)
            );
            assert!(!crate::account_gate::room_unlocked());
            assert_eq!(
                use_recovery_key(&args(vec![text(&recovery_key)])).unwrap(),
                HostValue::Bool(true),
                "positive control: the recovery key unlocks"
            );
            assert!(with_database(|_| Ok(())).is_ok());

            #[cfg(any(target_os = "macos", target_os = "windows"))]
            {
                assert!(lock_now());
                locked(with_database(|_| Ok(())), "locked before mac_login");
                let answer =
                    futures::executor::block_on(mac_login(&args(vec![text("unlock")])).unwrap())
                        .unwrap();
                assert_eq!(
                    answer,
                    HostValue::Bool(true),
                    "positive control: mac_login unlocks"
                );
                assert!(with_database(|_| Ok(())).is_ok());
            }
            drop(room);
        },
    );
}

#[test]
fn client_scope_ends_only_with_a_verified_owner_pin() {
    isolated("client_scope_ends_only_with_a_verified_owner_pin", || {
        let _room = locked_account_room_with_filing_pin();
        assert_eq!(
            owner_async("verify_owner_pin", "0817").unwrap(),
            HostValue::Bool(true)
        );
        create_taxpayer(OTHER_ROOT, "Other Trading Corp");
        set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
        crate::account_gate::lock_room_unlocked();
        assert_eq!(
            verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
            HostValue::Bool(true)
        );
        crate::account_gate::lock_room_unlocked();
        assert_eq!(
            owner_async("verify_owner_pin", "9999").unwrap(),
            HostValue::Bool(false),
            "a wrong owner PIN is not proof"
        );
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some(OTHER_ROOT),
            "a wrong owner PIN neither clears nor opens the client session"
        );
        assert!(!crate::account_gate::room_unlocked());
        assert_eq!(
            owner_async("verify_owner_pin", "0817").unwrap(),
            HostValue::Bool(true),
            "the verified owner proof ends the stale client session and opens the owner's room"
        );
        assert!(crate::account_gate::room_unlocked());
        assert_eq!(
            crate::account_gate::client_scope().unwrap(),
            None,
            "a verified owner proof ends the client scope"
        );
        crate::account_gate::lock_room_unlocked();
        assert_eq!(
            verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
            HostValue::Bool(true)
        );
        assert!(
            crate::client_session::register(gpui_shell::HostModule::new("bir"))
                .call("set_client_session", &args(vec![HostValue::Bool(false)]))
                .is_err(),
            "the frame's false bit is not even a host verb now"
        );
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some(OTHER_ROOT),
            "the frame's false bit is not proof and cannot end the scope"
        );
        assert!(set_taxpayer_pin(&args(vec![text(ROOT), text("9999")])).is_err());
        assert_eq!(
            owner_async("verify_owner_pin", "0817").unwrap(),
            HostValue::Bool(true)
        );
        assert!(crate::account_gate::room_unlocked());
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
    });
}

#[test]
fn lock_screen_client_sign_in_scopes_and_logout_never_reopens_owner() {
    isolated(
        "lock_screen_client_sign_in_scopes_and_logout_never_reopens_owner",
        || {
            let _room = locked_account_room_with_filing_pin();
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
                HostValue::Bool(true),
                "the client's verified PIN is the lock-screen entry"
            );
            assert_eq!(
                crate::account_gate::client_scope().unwrap().as_deref(),
                Some(OTHER_ROOT)
            );
            // The frame's client logout no longer calls a host end verb at all. Even with the
            // process unlock still present, the persisted client scope keeps every owner write shut.
            assert!(set_taxpayer_pin(&args(vec![text(ROOT), text("9999")])).is_err());
            assert!(set_setting(&args(vec![text("owner-write"), text("1")])).is_err());
        },
    );
}

#[test]
fn an_owner_pin_change_revokes_the_existing_unlock() {
    isolated("an_owner_pin_change_revokes_the_existing_unlock", || {
        let room = locked_account_room_with_filing_pin();
        assert_eq!(
            verify_admin_pin(&args(vec![text("0817")])).unwrap(),
            HostValue::Bool(true)
        );
        assert!(crate::account_gate::room_unlocked());
        owner_async("set_owner_pin", "2468").unwrap();
        assert_eq!(
            owner_async("verify_owner_pin", "2468").unwrap(),
            HostValue::Bool(true)
        );
        let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
        let connection = rusqlite::Connection::open(layout.device_db()).unwrap();
        connection
            .execute(
                "UPDATE owner_lock SET biometrics_on = 1 WHERE room_id = ?1",
                [bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test").as_str()],
            )
            .unwrap();
        drop(connection);
        owner_async("set_owner_pin", "1357").unwrap();
        let biometrics_on: i64 = rusqlite::Connection::open(layout.device_db())
            .unwrap()
            .query_row(
                "SELECT biometrics_on FROM owner_lock WHERE room_id = ?1",
                [bir_core::rooms::room_id_for("https://api.buwiz.test", "lock-test").as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(biometrics_on, 1, "a PIN change keeps the biometric choice");
        assert!(
            !crate::account_gate::room_unlocked(),
            "the unlock that existed before the owner PIN change is revoked"
        );
        assert!(set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).is_err());
    });
}

#[test]
fn a_client_pin_lock_without_an_owner_credential_can_set_and_verify_the_first_owner_pin() {
    isolated(
        "a_client_pin_lock_without_an_owner_credential_can_set_and_verify_the_first_owner_pin",
        || {
            let room = LegacyRoom::open();
            create_taxpayer(OTHER_ROOT, "Other Trading Corp");
            setup_helpdesk(&args(vec![text("1111")])).unwrap();
            set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
            with_database(|db| {
                db.delete_setting(ADMIN_PIN_HASH).map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            mark_account_room(&room);

            assert!(
                lock_now(),
                "a client PIN is still a lock the room can apply"
            );
            assert!(!crate::account_gate::room_unlocked());
            locked(list_profiles(), "bir list_profiles");
            let before = owner_state();
            assert_eq!(before["has_pin"], false);
            assert_eq!(before["has_credential"], false);
            assert_eq!(
                before["unlocked"], true,
                "with no owner credential the state maps to Set PIN even while the process lock refuses data"
            );

            owner_async("set_owner_pin", "1357").unwrap();
            assert!(
                crate::account_gate::room_unlocked(),
                "the first owner PIN is itself the owner proof and opens the room"
            );
            assert_eq!(
                owner_async("verify_owner_pin", "1357").unwrap(),
                HostValue::Bool(true)
            );
            assert!(crate::account_gate::room_unlocked());
        },
    );
}

#[test]
fn a_client_unlock_is_locked_by_lock_now() {
    isolated("a_client_unlock_is_locked_by_lock_now", || {
        let _room = locked_account_room_with_filing_pin();
        assert_eq!(
            owner_async("verify_owner_pin", "0817").unwrap(),
            HostValue::Bool(true)
        );
        create_taxpayer(OTHER_ROOT, "Other Trading Corp");
        set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
        crate::account_gate::lock_room_unlocked();
        assert_eq!(
            verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
            HostValue::Bool(true)
        );
        assert!(crate::account_gate::room_unlocked());
        assert!(lock_now());
        assert!(!crate::account_gate::room_unlocked());
        assert!(set_taxpayer_pin(&args(vec![text(ROOT), text("0817")])).is_err());
    });
}

#[test]
fn a_verify_in_flight_at_sign_out_cannot_reunlock_the_room() {
    isolated(
        "a_verify_in_flight_at_sign_out_cannot_reunlock_the_room",
        || {
            let room = locked_account_room_with_filing_pin();
            let module = crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"));
            *crate::owner_lock_module::hold::HELD.0.lock().unwrap() = true;
            let future = module
                .begin("verify_owner_pin", &args(vec![text("0817")]))
                .unwrap();
            crate::session::close(crate::session::Reason::SignOut);
            let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
            let (_other_handle, _) = crate::session::open_legacy_in_place_for_test(
                &layout,
                "other-account".into(),
                "https://api.buwiz.test".into(),
            )
            .unwrap();
            crate::account_gate::set_unlocked(true);
            *crate::owner_lock_module::hold::HELD.0.lock().unwrap() = false;
            crate::owner_lock_module::hold::HELD.1.notify_all();
            let _ = futures::executor::block_on(future);
            assert!(
                !crate::account_gate::room_unlocked(),
                "the finished proof belongs to the signed-out account and epoch"
            );
            drop(room);
        },
    );
}

#[test]
fn a_totp_only_room_requires_totp_then_set_pin_before_unlock() {
    isolated(
        "a_totp_only_room_requires_totp_then_set_pin_before_unlock",
        || {
            let room = LegacyRoom::open();
            create_taxpayer(ROOT, "Example Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
            set_taxpayer_totp(&args(vec![
                text(ROOT),
                text(SECRET),
                text(&current_totp(SECRET)),
            ]))
            .unwrap();
            mark_account_room(&room);
            crate::account_gate::lock_room_unlocked();

            let before = owner_state();
            assert_eq!(before["needs_totp"], true);
            assert_eq!(before["totp_proven"], false);
            assert_eq!(before["unlocked"], false);
            assert!(
                owner_async("set_owner_pin", "0817").is_err(),
                "Set PIN is refused before the authenticator proof"
            );
            let module = crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"));
            assert_eq!(
                module
                    .call("verify_owner_totp", &args(vec![text("000000")]))
                    .unwrap(),
                HostValue::Bool(false)
            );
            assert_eq!(
                module
                    .call(
                        "verify_owner_totp",
                        &args(vec![text(&current_totp(SECRET))])
                    )
                    .unwrap(),
                HostValue::Bool(true)
            );
            let proven = owner_state();
            assert_eq!(proven["totp_proven"], true);
            assert_eq!(
                proven["unlocked"], false,
                "the TOTP proves ownership but does not itself unlock"
            );
            assert!(lock_now());
            let after_lock = owner_state();
            assert_eq!(
                after_lock["totp_proven"], false,
                "a proof from before the lock cannot be reused after it"
            );
            assert!(
                owner_async("set_owner_pin", "0817").is_err(),
                "a fresh authenticator proof is required after the lock"
            );
            assert_eq!(
                module
                    .call(
                        "verify_owner_totp",
                        &args(vec![text(&current_totp(SECRET))])
                    )
                    .unwrap(),
                HostValue::Bool(true)
            );
            owner_async("set_owner_pin", "0817").unwrap();
            let adopted = owner_state();
            assert_eq!(adopted["has_pin"], true);
            assert_eq!(adopted["unlocked"], true);
            assert!(list_profiles().is_ok());
        },
    );
}

#[test]
fn a_lost_device_store_gives_no_client_unlock() {
    isolated("a_lost_device_store_gives_no_client_unlock", || {
        let room = locked_account_room_with_filing_pin();
        assert_eq!(
            owner_async("verify_owner_pin", "0817").unwrap(),
            HostValue::Bool(true)
        );
        create_taxpayer(OTHER_ROOT, "Other Trading Corp");
        set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
        crate::account_gate::lock_room_unlocked();
        bir_core::rooms::release_held_device_store(&bir_core::rooms::Layout::at(
            room.folder.path(),
        ));
        std::fs::remove_file(room.folder.path().join("device.db")).unwrap();
        assert!(
            verify_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).is_err(),
            "without the persisted client count there is no client unlock"
        );
        assert!(!crate::account_gate::room_unlocked());
    });
}

#[test]
fn archive_and_delete_read_a_non_ascii_tin_root_by_characters() {
    isolated(
        "archive_and_delete_read_a_non_ascii_tin_root_by_characters",
        || {
            let _room = LegacyRoom::open();
            let tin = text("12345678é");
            // Before tin_root_chars both calls panicked at the byte boundary inside é; either host answer is fine here.
            let _ = set_profile_archived(&args(vec![tin.clone(), HostValue::Bool(true)]));
            let _ = delete_profile(&args(vec![tin]));
        },
    );
}

#[test]
fn a_device_store_read_error_fails_the_owner_lock_closed() {
    isolated(
        "a_device_store_read_error_fails_the_owner_lock_closed",
        || {
            let room = LegacyRoom::open();
            mark_account_room(&room);
            let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
            let damaged = room.folder.path().join("damaged-device.db");
            std::fs::write(&damaged, b"not a sqlite store").unwrap();
            bir_core::rooms::release_held_device_store(&layout);
            std::fs::rename(damaged, layout.device_db()).unwrap();
            let module = crate::owner_lock_module::register(gpui_shell::HostModule::new("bir"));
            assert!(
                module
                    .call("owner_lock_state", &HostArguments::new(vec![]))
                    .is_err(),
                "a store read error is not a room without a lock"
            );
        },
    );
}

#[test]
fn first_email_sign_in_on_an_empty_device_is_not_a_client() {
    isolated(
        "first_email_sign_in_on_an_empty_device_is_not_a_client",
        || {
            let folder = tempfile::tempdir().unwrap();
            bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
            assert!(
                !crate::bir_module::room_is_open(),
                "the empty-device case starts before any room or filing database"
            );
            let host = module();
            let future = host.begin(
                "cloud_account_email_start",
                &args(vec![text("first@example.com")]),
            );
            if let Err(error) = future {
                panic!(
                    "the exported first-sign-in verb is refused before any client record can exist: {error}"
                );
            }
            bir_core::platform::set_device_dir_override(None);
        },
    );
}

fn sign_other_client_in() {
    assert_eq!(
        owner_async("verify_owner_pin", "0817").unwrap(),
        HostValue::Bool(true)
    );
    create_taxpayer(OTHER_ROOT, "Other Trading Corp");
    set_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap();
    crate::account_gate::lock_room_unlocked();
    assert_eq!(
        sign_in_taxpayer_pin(&args(vec![text(OTHER_ROOT), text("2468")])).unwrap(),
        HostValue::Bool(true)
    );
    assert_eq!(
        crate::account_gate::client_scope().unwrap().as_deref(),
        Some(OTHER_ROOT)
    );
}

fn owner_verb_is_refused_without_an_open_room() {
    let answer = module().call("set_setting", &args(vec![text("probe"), text("1")]));
    let refused = match answer {
        Err(error) => error
            .message()
            .contains(crate::client_scope::CLIENT_WRITE_REFUSED),
        Ok(_) => false,
    };
    assert!(
        refused,
        "the roomless persisted client scope fails closed, not owner"
    );
}

#[test]
fn a_client_scope_survives_sign_out_as_a_refusal_not_an_owner_view() {
    isolated(
        "a_client_scope_survives_sign_out_as_a_refusal_not_an_owner_view",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            crate::session::close(crate::session::Reason::SignOut);
            assert!(!crate::bir_module::room_is_open());
            owner_verb_is_refused_without_an_open_room();
        },
    );
}

#[test]
fn a_client_scope_survives_a_transient_block_as_a_refusal_not_an_owner_view() {
    isolated(
        "a_client_scope_survives_a_transient_block_as_a_refusal_not_an_owner_view",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            let epoch = crate::session::snapshot().epoch;
            assert!(crate::session::block_open_room(
                epoch,
                "test transient".into()
            ));
            assert!(!crate::bir_module::room_is_open());
            owner_verb_is_refused_without_an_open_room();
        },
    );
}

#[test]
fn an_unreadable_room_store_is_not_no_rooms() {
    isolated("an_unreadable_room_store_is_not_no_rooms", || {
        let room = locked_account_room_with_filing_pin();
        sign_other_client_in();
        crate::session::close(crate::session::Reason::SignOut);
        let layout = bir_core::rooms::Layout::at(room.folder.path().to_path_buf());
        std::fs::write(layout.device_db(), b"not a sqlite store").unwrap();
        assert!(crate::account_gate::client_scope().is_err());
        owner_verb_is_refused_without_an_open_room();
    });
}

#[test]
fn an_owner_pin_retires_legacy_admin_totp_and_open_verbs() {
    isolated(
        "an_owner_pin_retires_legacy_admin_totp_and_open_verbs",
        || {
            let _room = locked_account_room_with_filing_pin();
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true),
                "the legacy PIN is adopted as the owner PIN once"
            );
            assert_eq!(
                with_database(|db| {
                    Ok(db
                        .taxpayer_credentials(ROOT)
                        .map_err(|error| HostError::new(error.to_string()))?
                        .pin_hash)
                })
                .unwrap(),
                None,
                "the one adoption clears the legacy taxpayer PIN hash"
            );
            with_database(|db| {
                db.set_taxpayer_pin_hash(ROOT, Some(&bir_core::crypto::hash_pin("0817")))
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_taxpayer_totp_secret(ROOT, Some(SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            let code = current_code(SECRET);
            let host = module();
            for (name, values) in [
                ("verify_admin_totp", vec![text(&code)]),
                (
                    "open_taxpayer_with_admin_totp",
                    vec![text(ROOT), text(&code)],
                ),
                (
                    "open_taxpayer_with_admin_pin",
                    vec![text(ROOT), text("0817")],
                ),
            ] {
                let answer = host
                    .call(name, &args(values))
                    .unwrap_or_else(|error| panic!("{name}: {}", error.message()));
                assert_eq!(
                    answer,
                    HostValue::Bool(false),
                    "{name}: an owner PIN retires the legacy admin credential"
                );
                assert!(
                    crate::account_gate::room_unlocked(),
                    "{name}: the refusal neither replaces nor removes the existing owner unlock"
                );
            }
        },
    );
}

#[test]
fn owner_lock_state_hides_owner_credential_facts_in_a_client_session() {
    isolated(
        "owner_lock_state_hides_owner_credential_facts_in_a_client_session",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            let state = crate::bir_module::to_json(
                &module()
                    .call("owner_lock_state", &HostArguments::new(vec![]))
                    .unwrap(),
            );
            for key in [
                "has_pin",
                "has_credential",
                "needs_totp",
                "totp_proven",
                "biometrics_on",
                "set_at",
            ] {
                assert!(state[key].is_null(), "{key}: {state}");
            }
            assert_eq!(state["room_open"], true);
        },
    );
}

#[test]
fn verify_admin_totp_reports_a_lock_that_refuses_the_unlock() {
    isolated(
        "verify_admin_totp_reports_a_lock_that_refuses_the_unlock",
        || {
            let _room = LegacyRoom::open();
            create_taxpayer(ROOT, "Example Trading Corp");
            setup_solo(&args(vec![text(ROOT)])).unwrap();
            with_database(|db| {
                db.set_taxpayer_totp_secret(ROOT, Some(SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            assert!(lock_now());
            LOCK_AFTER_ADMIN_TOTP_CHECK.with(|lock| lock.set(true));
            let answer = module().call(
                "verify_admin_totp",
                &args(vec![text(&current_code(SECRET))]),
            );
            LOCK_AFTER_ADMIN_TOTP_CHECK.with(|lock| lock.set(false));
            assert_eq!(
                answer.unwrap(),
                HostValue::Bool(false),
                "a correct TOTP whose unlock is refused answers false, not success"
            );
            assert!(!crate::account_gate::room_unlocked());
        },
    );
}

#[test]
fn use_recovery_key_reports_a_lock_that_refuses_the_unlock() {
    isolated(
        "use_recovery_key_reports_a_lock_that_refuses_the_unlock",
        || {
            let _room = locked_legacy_room();
            with_lock_database(|db| {
                db.set_setting(
                    RECOVERY_KEY_HASH,
                    &bir_core::crypto::hash_recovery_key("recovery words"),
                )
                .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            LOCK_AFTER_RECOVERY_KEY_CHECK.with(|lock| lock.set(true));
            let answer = module().call("use_recovery_key", &args(vec![text("recovery words")]));
            LOCK_AFTER_RECOVERY_KEY_CHECK.with(|lock| lock.set(false));
            assert_eq!(
                answer.unwrap(),
                HostValue::Bool(false),
                "a correct recovery key whose unlock is refused answers false"
            );
            assert!(!crate::account_gate::room_unlocked());
            assert!(
                with_lock_database(|db| setting(db, RECOVERY_KEY_HASH))
                    .unwrap()
                    .is_some(),
                "a refused recovery unlock must not burn the key"
            );
            assert_eq!(
                module()
                    .call("use_recovery_key", &args(vec![text("recovery words")]))
                    .unwrap(),
                HostValue::Bool(true),
                "the same key still answers the retry"
            );
            assert!(crate::account_gate::room_unlocked());
            assert!(
                with_lock_database(|db| setting(db, RECOVERY_KEY_HASH))
                    .unwrap()
                    .is_none(),
                "the successful recovery unlock burns the one-use key"
            );
        },
    );
}

#[test]
fn mac_login_reports_a_lock_that_refuses_the_unlock() {
    isolated("mac_login_reports_a_lock_that_refuses_the_unlock", || {
        let _room = locked_legacy_room();
        MAC_LOGIN_TEST_MATCH.with(|yes| yes.set(true));
        LOCK_AFTER_MAC_LOGIN_CHECK.with(|lock| lock.set(true));
        let future = module()
            .begin("mac_login", &args(vec![text("unlock")]))
            .unwrap();
        let answer = futures::executor::block_on(future);
        MAC_LOGIN_TEST_MATCH.with(|yes| yes.set(false));
        LOCK_AFTER_MAC_LOGIN_CHECK.with(|lock| lock.set(false));
        assert_eq!(
            answer.unwrap(),
            HostValue::Bool(false),
            "an OS proof whose unlock is refused answers false"
        );
        assert!(!crate::account_gate::room_unlocked());
    });
}

#[test]
fn cloud_sign_in_is_allowed_roomless_but_never_inside_a_client_session() {
    isolated(
        "cloud_sign_in_is_allowed_roomless_but_never_inside_a_client_session",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            let active = module().begin(
                "cloud_account_email_start",
                &args(vec![text("owner@example.com")]),
            );
            assert!(
                active.is_err_and(|error| error
                    .message()
                    .contains(crate::client_scope::CLIENT_WRITE_REFUSED)),
                "an open client session cannot start account sign-in"
            );
            crate::session::close(crate::session::Reason::SignOut);
            let roomless = module().begin(
                "cloud_account_email_start",
                &args(vec![text("owner@example.com")]),
            );
            assert!(
                roomless.is_ok(),
                "the way back after sign-out is not blocked by the persisted client record"
            );
        },
    );
}

fn assert_owner_proof_cleared_client_and_unlocked(verb: &str) {
    assert!(
        crate::account_gate::room_unlocked(),
        "{verb} did not open the owner's room"
    );
    assert_eq!(
        crate::account_gate::client_scope().unwrap(),
        None,
        "{verb} did not end the client"
    );
}

#[test]
fn owner_pin_in_a_stale_client_session_clears_it_and_unlocks() {
    isolated(
        "owner_pin_in_a_stale_client_session_clears_it_and_unlocks",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            crate::account_gate::lock_room_unlocked();
            assert_eq!(
                owner_async("verify_owner_pin", "0817").unwrap(),
                HostValue::Bool(true)
            );
            assert_owner_proof_cleared_client_and_unlocked("verify_owner_pin");
        },
    );
}

#[test]
fn recovery_key_in_a_stale_client_session_clears_it_and_unlocks() {
    isolated(
        "recovery_key_in_a_stale_client_session_clears_it_and_unlocks",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            crate::account_gate::lock_room_unlocked();
            with_lock_database(|db| {
                db.set_setting(
                    RECOVERY_KEY_HASH,
                    &bir_core::crypto::hash_recovery_key("recovery words"),
                )
                .map_err(|e| HostError::new(e.to_string()))
            })
            .unwrap();
            assert_eq!(
                module()
                    .call("use_recovery_key", &args(vec![text("recovery words")]))
                    .unwrap(),
                HostValue::Bool(true)
            );
            assert_owner_proof_cleared_client_and_unlocked("use_recovery_key");
        },
    );
}

#[test]
fn a_wrong_computer_login_in_a_client_session_neither_clears_nor_unlocks() {
    isolated(
        "a_wrong_computer_login_in_a_client_session_neither_clears_nor_unlocks",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            crate::account_gate::lock_room_unlocked();
            let future = module()
                .begin("mac_login", &args(vec![text("unlock")]))
                .unwrap();
            assert_eq!(
                futures::executor::block_on(future).unwrap(),
                HostValue::Bool(false)
            );
            assert!(
                crate::account_gate::client_scope().unwrap().is_some(),
                "a wrong computer login cleared the client"
            );
            assert!(
                !crate::account_gate::room_unlocked(),
                "a wrong computer login opened the owner's room"
            );
        },
    );
}

#[test]
fn computer_login_in_a_stale_client_session_ends_it_locked() {
    isolated(
        "computer_login_in_a_stale_client_session_ends_it_locked",
        || {
            let _room = locked_account_room_with_filing_pin();
            sign_other_client_in();
            crate::account_gate::lock_room_unlocked();
            MAC_LOGIN_TEST_MATCH.with(|yes| yes.set(true));
            let future = module()
                .begin("mac_login", &args(vec![text("unlock")]))
                .unwrap();
            assert_eq!(
                futures::executor::block_on(future).unwrap(),
                HostValue::Bool(false),
                "a device login ends the client session but does not open the owner's room"
            );
            MAC_LOGIN_TEST_MATCH.with(|yes| yes.set(false));
            assert_eq!(
                crate::account_gate::client_scope().unwrap(),
                None,
                "mac_login did not end the client"
            );
            assert!(
                !crate::account_gate::room_unlocked(),
                "mac_login opened the owner's room out of a client session"
            );
        },
    );
}

#[test]
fn a_wrong_recovery_key_neither_clears_nor_unlocks() {
    isolated("a_wrong_recovery_key_neither_clears_nor_unlocks", || {
        let _room = locked_account_room_with_filing_pin();
        sign_other_client_in();
        crate::account_gate::lock_room_unlocked();
        let hashed = bir_core::crypto::hash_recovery_key("recovery words");
        with_lock_database(|db| {
            db.set_setting(RECOVERY_KEY_HASH, &hashed)
                .map_err(|e| HostError::new(e.to_string()))
        })
        .unwrap();
        assert_eq!(
            module()
                .call("use_recovery_key", &args(vec![text("wrong words")]))
                .unwrap(),
            HostValue::Bool(false)
        );
        assert!(!crate::account_gate::room_unlocked());
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some(OTHER_ROOT),
            "a wrong recovery key cleared the client record"
        );
        assert!(
            with_lock_database(|db| setting(db, RECOVERY_KEY_HASH))
                .unwrap()
                .is_some(),
            "a wrong recovery key burned the key"
        );
    });
}
