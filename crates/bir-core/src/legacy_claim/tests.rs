//! PLAN §A.8, A2: the claim's tests. Every one runs in a temporary device folder of its own.

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;

use super::files::{BACKUP_BUSY_LIMIT_MS, BACKUP_TIME_LIMIT_MS};
use super::fixtures::*;
use super::*;

fn open_room_guarded(
    layout: &crate::rooms::Layout,
    room: &crate::rooms::RoomId,
) -> Result<crate::db::Database, crate::rooms::DeviceStoreError> {
    // The production rule (G1), both halves — the started half and the move-evidence half —
    // never a copy of it here: a copy drifts, and the drift is invisible exactly where it matters.
    crate::legacy_claim::room_open_allowed(layout, room)
        .map_err(|why| crate::rooms::DeviceStoreError::Io(std::io::Error::other(why)))?;
    crate::db::Database::open(layout.room_database(room)).map_err(|error| match error {
        crate::db::DbError::Sqlite(sqlite) => crate::rooms::DeviceStoreError::Sqlite(sqlite),
        other => crate::rooms::DeviceStoreError::Io(std::io::Error::other(other.to_string())),
    })
}

/// The claim of `who` from start to end, for a file with no lock.
fn claim_unlocked(install: &Install, who: &Claimant) -> Outcome {
    let claim = install.claim();
    match claim.start(who) {
        Start::Ready(ready) => ready.claim(&claim),
        other => panic!("not ready: {other:?}"),
    }
}

/// Unlock `who`'s locked claim with `credential` and run it.
fn claim_locked(install: &Install, who: &Claimant, credential: LegacyCredential<'_>) -> Outcome {
    let claim = install.claim();
    match claim.start(who) {
        Start::Locked(locked) => match locked.unlock(&claim, credential) {
            Ok(ready) => ready.claim(&claim),
            Err(_) => panic!("refused"),
        },
        other => panic!("not locked: {other:?}"),
    }
}

/// Run a claim for `who` and cut it at `point` (a kill there). The locks go with the "process".
fn claim_cut_at(install: &Install, who: &Claimant, point: Cut) {
    let claim = install.claim();
    let Start::Ready(ready) = claim.start(who) else {
        panic!("not ready");
    };
    CUT_AT.with(|at| at.set(Some(point)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(result.is_err(), "the claim was not cut at {point:?}");
}

/// Run a locked claim for `who` (unlocked with `pin`) and cut it at `point`, as a kill there.
fn locked_claim_cut_at(install: &Install, who: &Claimant, pin: &str, point: Cut) {
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(who) else {
        panic!("not locked")
    };
    let ready = match locked.unlock(&claim, LegacyCredential::Pin(pin)) {
        Ok(ready) => ready,
        Err(_) => panic!("refused"),
    };
    CUT_AT.with(|at| at.set(Some(point)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(result.is_err(), "the claim was not cut at {point:?}");
}

/// Shape the record as the pre-backup mover wrote it: no logical copy proof was
/// recorded then, so the compatibility path proves the byte copy once.
fn make_pre_backup_record(claim: &LegacyClaim) {
    let mut record = claim.record().unwrap().unwrap();
    record.copy_proof = None;
    record.hash_checked = false;
    claim.write_record(&record).unwrap();
}

/// Run `observe` when the claim reaches `point`.
fn at_point(point: Cut, observe: impl FnOnce() + 'static) {
    AT_POINT.with(|slot| *slot.borrow_mut() = Some((point, Box::new(observe))));
}

fn done_room(outcome: &Outcome) -> RoomId {
    match outcome {
        Outcome::Done { room, .. } => room.clone(),
        other => panic!("not done: {other:?}"),
    }
}

fn migrated_aside_paths(install: &Install) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(rooms) = std::fs::read_dir(install.layout.rooms_dir()) {
        for room in rooms.flatten() {
            if let Ok(entries) = std::fs::read_dir(room.path()) {
                paths.extend(entries.flatten().map(|entry| entry.path()).filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("bir_data.migrated-") && name.ends_with(".db")
                        })
                }));
            }
        }
    }
    paths.sort();
    paths
}

fn migrated_aside_names(install: &Install) -> Vec<String> {
    let mut names: Vec<String> = migrated_aside_paths(install)
        .into_iter()
        .filter_map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names
}

fn device_wide_migrated_aside_names(install: &Install) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(install.dir())
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.migrated-") && name.ends_with(".db"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Whether the exact original bytes survive anywhere under the device folder after the move.
/// The preservation location is intentionally not part of the assertion: a later sweep may keep
/// the proven plaintext inside the claiming room rather than at the device-wide legacy path.
fn original_bytes_are_preserved_somewhere(install: &Install, original: &[u8]) -> bool {
    fn visit(dir: &std::path::Path, original: &[u8]) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        entries.flatten().any(|entry| {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                return false;
            };
            if kind.is_dir() {
                visit(&path, original)
            } else {
                kind.is_file() && std::fs::read(&path).is_ok_and(|bytes| bytes == original)
            }
        })
    }
    visit(install.dir(), original)
}

/// #1055: once the move is proven, the plaintext original is preserved only inside the
/// claiming account's own room. Nothing device-wide may keep one account's plaintext data.
#[test]
fn a_completed_move_keeps_the_plaintext_original_inside_the_claiming_room() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let outcome = claim_unlocked(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(
        device_wide_migrated_aside_names(&install),
        Vec::<String>::new(),
        "no device-wide plaintext copy"
    );
    let asides = migrated_aside_paths(&install);
    assert_eq!(asides.len(), 1, "the proven original remains preserved");
    assert!(
        asides[0].starts_with(install.layout.room_dir(&room)),
        "the preserved original belongs to the claiming room"
    );
}

fn zips(install: &Install) -> Vec<String> {
    let mut zips = install
        .names("backups")
        .into_iter()
        .filter(|name| name.ends_with(".zip"))
        .collect::<Vec<_>>();
    if let Ok(rooms) = std::fs::read_dir(install.layout.rooms_dir()) {
        for room in rooms.flatten() {
            if let Ok(entries) = std::fs::read_dir(room.path()) {
                zips.extend(entries.flatten().filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.ends_with(".zip").then_some(name)
                }));
            }
        }
    }
    zips.sort();
    zips
}

/// F1: the move uses the restore's queue rule. Plain Queued rows come back as Drafts;
/// every row with send evidence keeps its send facts under the durable restore hold,
/// and the room-local guard stays up so the worker cannot recover or PUT it.
#[test]
fn the_move_holds_send_evidence_and_demotes_only_plain_queued_rows() {
    let install = Install::new();
    close(unlocked(&install));
    let cases = [
        ("plain", serde_json::json!({"status":"Queued"})),
        (
            "claim",
            serde_json::json!({"status":"Queued","submission_claim_token":"old","submission_claimed_at":"2020-01-01T00:00:00Z","submission_claim_lease_until":"2020-01-01T00:01:00Z"}),
        ),
        (
            "put",
            serde_json::json!({"status":"Queued","submission_claim_token":"old","submission_claimed_at":"2020-01-01T00:00:00Z","submission_put_started_at":"2020-01-01T00:00:30Z"}),
        ),
        (
            "relay",
            serde_json::json!({"status":"Queued","relay_pending":"pending"}),
        ),
    ];
    {
        let db = install.open_legacy();
        for (index, (name, data)) in cases.iter().enumerate() {
            db.conn.execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json, updated_at)
                 VALUES ('12345678800000', '2551Q', 2025, ?1, ?2, 'Queued', ?3, '2025-01-01T00:00:00Z')",
                rusqlite::params![index as i64 + 1, format!("Q{}", index + 1), serde_json::to_string(data).unwrap()],
            ).unwrap();
        }
        db.close().unwrap();
    }
    let who = account("owner");
    let outcome = claim_unlocked(&install, &who);
    let room_id = done_room(&outcome);
    let room_file = install.room_file(&room_id);
    assert!(
        crate::restore_guard::restored_rows_pending(&room_file),
        "send evidence keeps the worker guard up"
    );
    let conn = rusqlite::Connection::open(&room_file).unwrap();
    for (index, (name, data)) in cases.iter().enumerate() {
        let key = format!("Q{}", index + 1);
        let (status, json): (String, String) = conn
            .query_row(
                "SELECT status, data_json FROM form_drafts WHERE period_key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        if *name == "plain" {
            assert_eq!(status, "Draft");
            let value: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert!(
                value["submission_error"]
                    .as_str()
                    .unwrap()
                    .contains("not sent"),
                "plain row json: {json}"
            );
        } else {
            assert_eq!(status, "Queued", "{name}");
            let stored: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(stored["restored_send_hold"], true, "{name} is held");
            for (key, expected) in data.as_object().unwrap() {
                if key == "submission_claim_lease_until" {
                    continue;
                }
                assert_eq!(&stored[key], expected, "{name}.{key} stays as stored");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- step 3

/// M2: the zip's one entry is the raw file, before any migration of this build, and the record keeps its old
/// `user_version`.
#[test]
fn the_safety_zip_is_the_raw_file() {
    let install = Install::new();
    close(unlocked(&install));
    // An older schema's version, as the raw file says it: the claim must record it, not this build's.
    raw(&install.legacy(), "PRAGMA user_version = 23", &[]);
    let raw_sha = files::sha256_file(&install.legacy()).unwrap();

    let who = account("a");
    let outcome = claim_unlocked(&install, &who);
    done_room(&outcome);
    let record = install.claim().record().unwrap().unwrap();
    assert_eq!(record.raw_user_version, Some(23));
    assert_eq!(record.raw_sha256.as_deref(), Some(raw_sha.as_str()));
    let zip = install
        .layout
        .room_dir(&RoomId::parse(record.room.as_deref().unwrap()).unwrap())
        .join(record.zip.as_ref().unwrap());
    assert_eq!(
        files::zip_entry_sha256(&zip).unwrap(),
        raw_sha,
        "the entry is the raw file"
    );
    assert_eq!(record.zip_sha256, Some(files::sha256_file(&zip).unwrap()));
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
    assert_eq!(
        archive
            .by_name(crate::rooms::ROOM_DB_FILE)
            .unwrap()
            .compression(),
        zip::CompressionMethod::Stored
    );
    let mark = crate::export::read_archive_account(&zip)
        .unwrap()
        .expect("a new backup names the account that made it");
    assert_eq!(mark.user_id, "a");
    assert_eq!(
        mark.origin,
        crate::rooms::room_origin("https://api.buwiz.com").unwrap()
    );
    // The format the previous version's Import restores: one top-level bir_data.db, which its check accepts.
    let restore = tempfile::tempdir().unwrap();
    let staged = crate::import::stage_database_zip(&zip, &restore.path().join("bir_data.db"));
    assert!(staged.is_ok(), "{:?}", staged.err());
}

// ---------------------------------------------------------------------------------------------- resume

/// M1: a cut after the link and before the unlink, and after the unlink and before the record: the files decide, no
/// legacy file is ever made again, and the room keeps every row.
#[test]
fn resume_never_creates_a_legacy_file() {
    for point in [Cut::AfterLink, Cut::AfterUnlink, Cut::AfterSafetyFiles] {
        let install = Install::new();
        close(unlocked(&install));
        let before = counts(&install.legacy());
        let who = account("a");
        claim_cut_at(&install, &who, point);

        // Any account's next launch finishes it.
        let claim = install.claim();
        match claim.start(&account("someone-else")) {
            Start::Finished(Outcome::Done { room, .. }) => {
                assert_eq!(room, room_of(&claim, &who), "{point:?}");
                assert_eq!(
                    counts(&install.room_file(&room))[..3],
                    before[..3],
                    "{point:?}: every row"
                );
            }
            other => panic!("{point:?}: {other:?}"),
        }
        assert!(!install.legacy().exists(), "{point:?}: no legacy file made");
        assert!(matches!(claim.start(&who), Start::Nothing), "{point:?}");
        assert!(!install.legacy().exists(), "{point:?}");
    }
}

/// M1: the move never puts the legacy file over a room file that has data (it is offered instead), and the low-level
/// move refuses a taken name.
#[test]
fn the_move_never_replaces_a_room_file() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    // This account's room already has data.
    install.layout.create_room_dir(&room).unwrap();
    let room_db = Database::open(install.room_file(&room)).unwrap();
    taxpayer(&room_db, "923456788", "Already Here");
    close(room_db);
    let room_before = std::fs::read(install.room_file(&room)).unwrap();
    assert!(matches!(
        claim.start(&who),
        Start::Offer(OfferStart::Open(_))
    ));
    assert_eq!(
        std::fs::read(install.room_file(&room)).unwrap(),
        room_before
    );
    assert!(install.legacy().exists());

    // The link itself refuses a taken name.
    let error =
        crate::safe_fs::link_no_replace(&install.legacy(), &install.room_file(&room)).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read(install.room_file(&room)).unwrap(),
        room_before
    );
}

/// M1: the zip is checked again just before the move; one changed since stops the move, and the next round copies again.
#[test]
fn zip_rechecked_before_the_move() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let Start::Ready(ready) = claim.start(&who) else {
        panic!("not ready")
    };
    let backups = install.layout.room_dir(&room_of(&claim, &who));
    at_point(Cut::AfterCopyRecorded, move || {
        for entry in std::fs::read_dir(&backups).unwrap().flatten() {
            std::fs::write(entry.path(), b"not the copy any more").unwrap();
        }
    });
    match ready.claim(&claim) {
        Outcome::Transient(transient) => {
            assert_eq!(transient.cause, TransientCause::FileChanged);
            assert!(!transient.copy_saved, "a bad copy is not a saved copy");
        }
        other => panic!("{other:?}"),
    }
    assert!(install.legacy().exists(), "not moved");
    assert!(
        !install
            .layout
            .rooms_dir()
            .join(room_of(&claim, &who).as_str())
            .join("bir_data.db")
            .exists()
    );
    // The next round writes a good copy, and finishes.
    let room = done_room(&claim_unlocked(&install, &who));
    assert!(install.room_file(&room).exists());
}

/// M4: the owner lock is held from the start to the move, so another opener is refused; it goes with the move.
#[test]
fn claim_holds_the_owner_lock() {
    let install = Install::new();
    close(unlocked(&install));
    let legacy = install.legacy();
    assert!(foreign_lock_free(&legacy));
    let claim = install.claim();
    let Start::Ready(ready) = claim.start(&account("a")) else {
        panic!("not ready")
    };
    assert!(!foreign_lock_free(&legacy), "held from step 1");
    let observed = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = observed.clone();
    let probe_path = legacy.clone();
    at_point(Cut::AfterLink, move || {
        seen.set(Some(foreign_lock_free(&probe_path)))
    });
    done_room(&ready.claim(&claim));
    assert_eq!(observed.get(), Some(false), "held during step 4");
    assert!(foreign_lock_free(&legacy), "released after the move");
}

// ---------------------------------------------------------------------------------------------- the offer

/// M4, N1: a legacy file seen after the claim is done is offered, never merged by itself; with a credential the
/// unlock comes first; "Add" imports its profiles and renames it, never replacing.
#[test]
fn a_reappearing_legacy_file_is_offered() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let room = done_room(&claim_unlocked(&install, &who));

    // The old version ran again: an empty file, then a new profile in it.
    let old = install.open_legacy();
    taxpayer(&old, "723456788", "Typed In The Old Version");
    close(old);
    let claim = install.claim();
    let Start::Offer(OfferStart::Open(offer)) = claim.start(&who) else {
        panic!("not offered")
    };
    assert!(install.legacy().exists(), "never merged by itself");
    assert_eq!(
        Offer::MESSAGE,
        "Tax profiles from an older version of Buwiz Forms were found on this device."
    );
    // Not now: dropped, and offered again next time.
    drop(offer);
    let Start::Offer(OfferStart::Open(offer)) = claim.start(&who) else {
        panic!("not offered again")
    };
    let room_db = Database::open(install.room_file(&room)).unwrap();
    let added = offer.add(&claim, &room_db).unwrap();
    assert_eq!(added.profiles, 1);
    assert_eq!(added.restored, 1, "the one offered profile is counted");
    assert_eq!(added.kept, 0);
    assert_eq!(added.skipped, 0);
    assert!(
        room_db
            .get_profile_by_tin("72345678800000")
            .unwrap()
            .is_some()
    );
    assert!(
        room_db
            .get_profile_by_tin("12345678800000")
            .unwrap()
            .is_some(),
        "the room's own data stays"
    );
    assert!(!install.legacy().exists());
    assert!(
        added
            .offered_file
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bir_data.offered-")
    );
    drop(room_db);
    assert!(matches!(claim.start(&who), Start::Nothing));

    // A reappeared file the old version locked asks its PIN before Add.
    let old = install.open_legacy();
    taxpayer(&old, "823456788", "Locked Again");
    old.set_setting("access_mode", "helpdesk").unwrap();
    old.set_setting("app_lock_pin_hash", &crate::crypto::hash_pin("4321"))
        .unwrap();
    close(old);
    let Start::Offer(OfferStart::Locked(locked)) = claim.start(&who) else {
        panic!("the unlock does not come first")
    };
    let locked = locked
        .unlock(&claim, LegacyCredential::Pin("0000"))
        .unwrap_err()
        .into_inner();
    assert!(locked.unlock(&claim, LegacyCredential::Pin("4321")).is_ok());
}

/// N1 (§A.3.5): an account whose room has data meets a locked legacy file only through the unlock, then the offer.
#[test]
fn an_account_with_data_gets_the_offer_through_the_unlock() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let who = account("b");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    install.layout.create_room_dir(&room).unwrap();
    let room_db = Database::open(install.room_file(&room)).unwrap();
    taxpayer(&room_db, "923456788", "Added After Not Mine");
    match claim.start(&who) {
        Start::Offer(OfferStart::Locked(_)) => {}
        other => panic!("{other:?}"),
    }
}

/// §A.3.6: what a whole-profile archive carries into the room (the offer's wording follows it). It carries each
/// profile, its submissions, drafts, receipts, data providers' names, yearly forms and year facts; it does not carry
/// settings, credentials (PINs, authenticators), eBIRForms filed returns (`legacy_filed_returns`), templates or alerts.
#[test]
fn what_the_offer_carries() {
    let install = Install::new();
    let db = unlocked(&install);
    db.save_submission(crate::db::Submission {
        id: None,
        tin: "12345678800000".into(),
        form_type: "1601C".into(),
        period: "2026-01".into(),
        status: "Submitted".into(),
        form_data: Default::default(),
        submitted_at: None,
        filename: Some("123456788000-1601C-012026.xml".into()),
        created_at: None,
        updated_at: None,
    })
    .unwrap();
    db.insert_legacy_filed_return(&crate::db::LegacyFiledReturn {
        id: None,
        sha256: "0".repeat(64),
        tin: "12345678800000".into(),
        form_identity: "1601C".into(),
        form_id: None,
        period: "2025-12".into(),
        amendment_version: None,
        email_copy: None,
        encrypted: false,
        source_filename: "old.xml".into(),
        raw_file: b"<xml/>".to_vec(),
        fields_json: "{}".into(),
        imported_at: None,
    })
    .unwrap();
    db.set_taxpayer_pin_hash("123456788", Some(&crate::crypto::hash_pin("1111")))
        .unwrap();
    db.set_setting("deadline_overrides", "[]").unwrap();
    close(db);

    let claim = install.claim();
    let room_id = crate::rooms::room_id_for("https://buwiz.example.test", "user-a");
    install.layout.create_room_dir(&room_id).unwrap();
    let room = Database::open(install.room_file(&room_id)).unwrap();
    // Through the offer's own code path (a client PIN is not an admin lock, so no unlock comes first).
    let lock = crate::db::hold_owner_lock(&install.legacy()).unwrap();
    let claim_room = super::ClaimRoom {
        room_id,
        origin: "https://buwiz.example.test".into(),
        user_id: "user-a".into(),
        email: Some("user-a@example.test".into()),
    };
    let added = files::add_offered(
        &claim,
        &room,
        &claim_room,
        crate::safe_fs::file_id(&install.legacy()).ok(),
    )
    .unwrap();
    drop(lock);
    assert_eq!(added.profiles, 1);
    assert!(
        added.restored >= 1,
        "the import's restored count reaches the offer result"
    );
    assert_eq!(added.kept, 0);
    assert_eq!(added.skipped, 0);
    let count = |table: &str| -> i64 {
        room.conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    assert_eq!(count("profiles"), 1);
    assert_eq!(count("form_drafts"), 1, "drafts are carried");
    assert_eq!(count("submissions"), 1, "submissions are carried");
    assert_eq!(
        count("legacy_filed_returns"),
        0,
        "eBIRForms filed returns are not carried"
    );
    assert_eq!(
        room.taxpayer_credentials("123456788").unwrap().pin_hash,
        None,
        "no credential is carried"
    );
    assert_eq!(
        room.get_setting("deadline_overrides").unwrap(),
        None,
        "no setting is carried"
    );
}

/// #524: Add sets the old file aside only when nothing was left unmatched or kept.
/// A repeated copy of the same data ties the room's rows, so those rows are kept and the
/// legacy file stays where a person can still inspect it.
#[test]
fn offer_add_leaves_the_file_in_place_when_anything_is_kept() {
    let install = Install::new();
    close(unlocked(&install));
    let claim = install.claim();
    let room_id = crate::rooms::room_id_for("https://buwiz.example.test", "user-a");
    install.layout.create_room_dir(&room_id).unwrap();
    let room = Database::open(install.room_file(&room_id)).unwrap();
    let first_copy_dir = tempfile::tempdir().unwrap();
    let first_copy = first_copy_dir.path().join("profiles.zip");
    crate::export::export_all_profiles_data(&install.open_legacy(), &first_copy).unwrap();
    crate::import::import_profile_data(&room, &first_copy).unwrap();

    let lock = crate::db::hold_owner_lock(&install.legacy()).unwrap();
    let claim_room = super::ClaimRoom {
        room_id,
        origin: "https://buwiz.example.test".into(),
        user_id: "user-a".into(),
        email: Some("user-a@example.test".into()),
    };
    let added = files::add_offered(
        &claim,
        &room,
        &claim_room,
        crate::safe_fs::file_id(&install.legacy()).ok(),
    )
    .unwrap();
    drop(lock);

    assert!(added.kept > 0, "the repeated copy is kept: {added:?}");
    assert!(
        install.legacy().exists(),
        "a kept row leaves the old file in place"
    );
    assert_eq!(added.offered_file, install.legacy());
}

/// #524: a crash mid-add — after the importing mark is written, before the import — is finished by
/// the retry: the import runs again and the offered rows land exactly once.
#[test]
fn a_crash_mid_add_is_finished_by_the_retry() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let room = done_room(&claim_unlocked(&install, &who));
    let old = install.open_legacy();
    taxpayer(&old, "723456788", "Typed In The Old Version");
    close(old);

    let claim = install.claim();
    let room_db = Database::open(install.room_file(&room)).unwrap();
    let Start::Offer(OfferStart::Open(offer)) = claim.start(&who) else {
        panic!("not offered")
    };
    crate::legacy_claim::cut_next_offer_after_importing_mark_for_test();
    assert!(
        offer.add(&claim, &room_db).is_err(),
        "the injected cut reaches the first add"
    );
    assert!(
        room_db
            .get_profile_by_tin("72345678800000")
            .unwrap()
            .is_none(),
        "nothing is imported before the cut"
    );

    let Start::Offer(OfferStart::Open(offer)) = claim.start(&who) else {
        panic!("not offered again after the cut")
    };
    let added = offer.add(&claim, &room_db).unwrap();
    assert_eq!(added.restored, 1, "the retry imports the offered profile");
    assert_eq!(
        room_db
            .conn
            .query_row("SELECT count(*) FROM profiles", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2,
        "the room's own profile plus the offered one, exactly once"
    );
    assert!(
        !install.legacy().exists(),
        "the retry finishes the rename aside"
    );
}

/// #524: a file already added to one account's room is never offered to another account (the
/// consumption mark is keyed by content and room), while the adding account keeps the offer so a
/// cut-off rename can finish.
#[test]
fn a_file_added_to_another_account_is_not_offered_to_this_one() {
    let install = Install::new();
    close(unlocked(&install));
    let first = account("a");
    let room = done_room(&claim_unlocked(&install, &first));
    let old = install.open_legacy();
    taxpayer(&old, "723456788", "Typed In The Old Version");
    close(old);

    let claim = install.claim();
    let room_db = Database::open(install.room_file(&room)).unwrap();
    let Start::Offer(OfferStart::Open(offer)) = claim.start(&first) else {
        panic!("not offered")
    };
    let added = offer.add(&claim, &room_db).unwrap();
    assert!(!install.legacy().exists(), "the add renames the file aside");

    // A copy of the same bytes reappears where the old version writes (a restored backup).
    std::fs::copy(&added.offered_file, install.legacy()).unwrap();

    let second = account("b");
    assert!(
        matches!(claim.start(&second), Start::Nothing),
        "another account is never offered a file this one consumed"
    );
    let Start::Offer(OfferStart::Open(_)) = claim.start(&first) else {
        panic!("the adding account keeps the offer")
    };
}

/// #524: an earlier record of the move governs a byte-for-byte reappearance even when no
/// add-consumption mark exists: nothing for every other account, still the owner's offer.
#[test]
fn an_earlier_record_of_the_move_governs_a_reappearance() {
    let install = Install::new();
    close(unlocked(&install));
    let before = std::fs::read(install.legacy()).unwrap();
    let who = account("a");
    let _room = done_room(&claim_unlocked(&install, &who));
    assert!(!install.legacy().exists(), "the move took the file");

    // The bytes come back where the old version writes (a restored backup); no add ever ran.
    std::fs::write(install.legacy(), before).unwrap();

    let claim = install.claim();
    let other = account("b");
    assert!(
        matches!(claim.start(&other), Start::Nothing),
        "the move's record keeps the reappearance nothing for another account"
    );
    let Start::Offer(OfferStart::Open(_)) = claim.start(&who) else {
        panic!("the owner is still offered the reappeared file")
    };
}

// ---------------------------------------------------------------------------------------------- the unlock

/// L1: a locked file opens only with its old credential, of each kind.
#[test]
fn locked_legacy_needs_its_old_credential() {
    struct Case {
        name: &'static str,
        make: fn(&Install),
        right: fn() -> LegacyCredential<'static>,
        by: UnlockedBy,
    }
    fn helpdesk_install(install: &Install) {
        close(helpdesk(install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    }
    let totp: fn() -> LegacyCredential<'static> =
        || LegacyCredential::AuthenticatorCode(Box::leak(totp_code(TOTP_SECRET).into_boxed_str()));
    let cases = [
        Case {
            name: "admin PIN",
            make: helpdesk_install,
            right: || LegacyCredential::Pin("1357"),
            by: UnlockedBy::Pin,
        },
        Case {
            name: "admin authenticator",
            make: helpdesk_install,
            right: totp,
            by: UnlockedBy::Authenticator,
        },
        Case {
            name: "recovery key",
            make: helpdesk_install,
            right: || LegacyCredential::RecoveryKey("abcd efgh jkmn pqrs"),
            by: UnlockedBy::RecoveryKey,
        },
        Case {
            name: "solo PIN",
            make: |install| close(solo(install, Some("2468"), None)),
            right: || LegacyCredential::Pin("2468"),
            by: UnlockedBy::Pin,
        },
        Case {
            name: "solo authenticator, no PIN",
            make: |install| close(solo(install, None, Some(TOTP_SECRET))),
            right: totp,
            by: UnlockedBy::Authenticator,
        },
        Case {
            name: "branch profile_pin_hash",
            make: |install| {
                close(solo(install, Some("2468"), None));
                // An older build left a different PIN on the owner's branch profile; the v22 heal would clear it.
                raw(
                    &install.legacy(),
                    "UPDATE profiles SET data_json = json_set(data_json, '$.profile_pin_hash', ?1)
                     WHERE tin = '12345678800000'",
                    &[&crate::crypto::hash_pin("8642")],
                );
            },
            right: || LegacyCredential::Pin("8642"),
            by: UnlockedBy::Pin,
        },
    ];
    for case in cases {
        let install = Install::new();
        (case.make)(&install);
        let who = account("owner");
        let claim = install.claim();
        let Start::Locked(locked) = claim.start(&who) else {
            panic!("{}: not locked", case.name)
        };
        // Wrong ones first: each is refused and nothing moves.
        let locked = locked
            .unlock(&claim, LegacyCredential::Pin("0000"))
            .unwrap_err()
            .into_inner();
        let locked = locked
            .unlock(
                &claim,
                LegacyCredential::AuthenticatorCode(&wrong_code(TOTP_SECRET)),
            )
            .unwrap_err()
            .into_inner();
        let locked = locked
            .unlock(&claim, LegacyCredential::RecoveryKey("ZZZZ-ZZZZ-ZZZZ-ZZZZ"))
            .unwrap_err()
            .into_inner();
        assert!(install.legacy().exists());
        assert!(
            claim.record().unwrap().is_none(),
            "{}: no record before the unlock (N3)",
            case.name
        );
        let ready = locked
            .unlock(&claim, (case.right)())
            .unwrap_or_else(|_| panic!("{}: the right credential was refused", case.name));
        assert_eq!(ready.unlocked_by(), case.by, "{}", case.name);
        let room = done_room(&ready.claim(&claim));
        assert!(install.room_file(&room).exists(), "{}", case.name);
        assert!(!install.legacy().exists(), "{}", case.name);
    }
}

/// L1: a client taxpayer's PIN opened only that client, so it never opens the whole file.
#[test]
fn a_client_pin_does_not_open_the_legacy_file() {
    for (name, make, client_pin) in [
        (
            "help desk client",
            (|install: &Install| close(helpdesk(install, "1357", None))) as fn(&Install),
            "5001",
        ),
        (
            "solo family member",
            |install| close(solo(install, Some("2468"), None)),
            "2222",
        ),
    ] {
        let install = Install::new();
        make(&install);
        let claim = install.claim();
        let Start::Locked(locked) = claim.start(&account("a")) else {
            panic!("{name}: not locked")
        };
        assert!(
            locked
                .unlock(&claim, LegacyCredential::Pin(client_pin))
                .is_err(),
            "{name}"
        );
        assert!(install.legacy().exists(), "{name}");
    }
}

/// Ruling 1 (the library's half; the page is A3a-2's): the computer's login opens the claim once, and only once.
#[test]
fn computer_login_is_accepted_once_per_claim() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&account("a")) else {
        panic!("not locked")
    };
    assert!(locked.offers_computer_login(&claim));
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .unwrap();
    assert_eq!(ready.unlocked_by(), UnlockedBy::ComputerLogin);
    // Cut mid-move (after the copy's record): the resume needs a new unlock, and L1's ruling offers the button
    // again — a person must never lose their fallback because the app was closed at the wrong second.
    CUT_AT.with(|at| at.set(Some(Cut::AfterCopyRecorded)));
    let cut = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(cut.is_err(), "the claim was not cut");
    let Start::Locked(locked) = claim.start(&account("a")) else {
        panic!("not locked")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "offered again for the resume (L1)"
    );
    assert!(
        locked
            .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
            .is_ok(),
        "the computer login opens the resume"
    );
}

#[test]
fn computer_login_without_os_proof_is_wrong_and_counted() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&account("a")) else {
        panic!("not locked")
    };
    assert!(
        locked
            .unlock(&claim, LegacyCredential::ComputerLogin { proven: false })
            .is_err(),
        "no OS proof never opens the file"
    );
    let row = crate::rooms::DeviceStore::open(&install.layout)
        .unwrap()
        .attempts(&crate::owner_lock::AttemptKey::legacy())
        .unwrap();
    assert_eq!(row.failures, 1, "the unproven try was counted");
}

/// Ruling 1, the clearances: the computer login is spent once per claim, never once forever. Usable once, refused
/// within the same claim, and usable again when that claim ends — at Done, and after a failure before the move (a
/// pre-move resume needs a new unlock: the person is never left without their fallback).
#[test]
fn computer_login_is_usable_again_when_the_claim_ends() {
    // Usable once, refused within the same claim, then the claim runs to Done.
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(locked.offers_computer_login(&claim), "offered first");
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .unwrap();
    // Cut mid-move (after the copy's record): the resume needs a new unlock, and L1's ruling offers the button
    // again — a kill before the move never strands the fallback. The refusal that remains is within one live
    // claim, no start() between the uses (a_second_use_within_one_live_claim_is_refused).
    CUT_AT.with(|at| at.set(Some(Cut::AfterCopyRecorded)));
    let cut = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(cut.is_err(), "the claim was not cut");
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "offered again for the resume (L1)"
    );
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .expect("the computer login opens the resume");
    done_room(&ready.claim(&claim));
    assert!(
        !install.claim().os_login_used().unwrap(),
        "the used mark is cleared at Done"
    );

    // A locked legacy file turning up after Done is a new round (offered, §A.3.6): the computer login opens it
    // again, because the first claim's end cleared the used mark.
    close(helpdesk(&install, "1357", None));
    let Start::Offer(OfferStart::Locked(locked_offer)) = claim.start(&a) else {
        panic!("not a locked offer for the new round")
    };
    locked_offer
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .expect("usable again in a new round after Done");

    // A failure before the move ends the claim: the computer login is not left spent.
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .unwrap();
    INJECT_AT.with(|at| at.set(Some(Inject::Zip)));
    match ready.claim(&claim) {
        Outcome::Transient(transient) => assert_eq!(transient.cause, TransientCause::DiskFull),
        other => panic!("{other:?}"),
    }
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked after the pre-move failure")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "offered again after a pre-move failure"
    );
    locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .expect("usable again after a pre-move failure");
}

// ---------------------------------------------------------------------------------------------- Not mine

/// Ruled: "Not mine" gives that account an empty room (its own, the caller's) and leaves the file for the next account.
#[test]
fn not_mine_gives_an_empty_room_and_leaves_the_file() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    locked.not_mine(&claim).unwrap();
    assert!(install.legacy().exists());
    assert!(
        !install.layout.rooms_dir().exists(),
        "nothing of the claim's in rooms/"
    );
    assert!(
        matches!(claim.start(&a), Start::DeclinedHere),
        "not offered to A again"
    );
    // The next account is offered the page, and the right one claims.
    let b = account("b");
    let room = done_room(&claim_locked(&install, &b, LegacyCredential::Pin("1357")));
    assert_eq!(room, room_of(&claim, &b));
    assert!(matches!(claim.start(&a), Start::Nothing));
}

/// Ruled: "Not mine" leaves `bir_data.db`, `-wal` and `-shm` byte for byte, and makes no `backups/` entry.
#[test]
fn not_mine_leaves_the_file_byte_for_byte() {
    let install = Install::new();
    // A crash image: commits still in the -wal, the -shm beside it, nothing holding them.
    let source_dir = tempfile::tempdir().unwrap();
    let source = source_dir.path().join("bir_data.db");
    let live = Database::open(&source).unwrap();
    live.conn
        .execute_batch("PRAGMA wal_autocheckpoint = 0;")
        .unwrap();
    live.set_setting("access_mode", "helpdesk").unwrap();
    live.set_setting("app_lock_pin_hash", &crate::crypto::hash_pin("1357"))
        .unwrap();
    taxpayer(&live, "423456788", "Client In The Wal");
    crash_copy(&source, &install.legacy());
    drop(live);
    let before = install.legacy_bytes();
    assert!(
        before[1].as_ref().is_some_and(|wal| !wal.is_empty()),
        "a -wal with commits"
    );
    assert!(before[2].is_some(), "a -shm");

    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&account("a")) else {
        panic!("not locked: the probe must read the -wal's commits")
    };
    locked.not_mine(&claim).unwrap();
    assert_eq!(install.legacy_bytes(), before, "byte for byte");
    assert!(zips(&install).is_empty(), "no zip in a Not mine round");
    assert!(install.names("backups").is_empty());
    assert!(
        install.names(SCRATCH_DIR).is_empty(),
        "the probe copy is gone"
    );
}

// ---------------------------------------------------------------------------------------------- who

/// Decision 12: the store-review account never claims; the file waits for a real account.
#[test]
fn a_practice_account_never_claims() {
    let install = Install::new();
    close(unlocked(&install));
    let before = install.legacy_bytes();
    let claim = install.claim();
    let practice = practice_account();
    let practice_room = crate::rooms::room_id_for(
        &crate::rooms::room_origin(&practice.server_url).unwrap(),
        &practice.user_id,
    );
    claim
        .store()
        .add_room(&crate::rooms::RoomRecord {
            room_id: practice_room.clone(),
            origin: crate::rooms::room_origin(&practice.server_url).unwrap(),
            user_id: practice.user_id.clone(),
            email: practice.email.clone(),
            created_at: "2026-12-06T00:00:00+00:00".into(),
            from_legacy: false,
            practice: true,
        })
        .unwrap();
    assert!(matches!(
        claim.start(&practice),
        Start::NotHere(NotHere::Practice)
    ));
    assert_eq!(install.legacy_bytes(), before);
    assert!(claim.record().unwrap().is_none());
    assert!(
        !install.room_file(&practice_room).exists(),
        "the practice row adopted the older data"
    );
    // A real account then claims it into the real account's own room.
    let real = account("real");
    let real_room = crate::rooms::room_id_for(
        &crate::rooms::room_origin(&real.server_url).unwrap(),
        &real.user_id,
    );
    assert_eq!(done_room(&claim_unlocked(&install, &real)), real_room);
}

/// N3: A reaches the unlock and leaves; a later sign-in of another account is never handed A's
/// claimed file — not even when the record is unfinished, stopped as early as its copy. B is
/// told nothing and gets an empty room; A's own next sign-in resumes and finishes in A's room.
#[test]
fn second_account_mid_claim_moves_nothing_into_the_first_room() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let (a, b) = (account("a"), account("b"));
    let claim = install.claim();
    let a_room = room_of(&claim, &a);
    // A reaches the page and leaves (the app is closed).
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    drop(locked);
    assert!(
        claim.record().unwrap().is_none(),
        "no room named before a credential passed"
    );
    // An earlier round by A that unlocked and was cut after its copy.
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .unwrap();
    CUT_AT.with(|at| at.set(Some(Cut::AfterCopyRecorded)));
    assert!(std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim))).is_err());
    assert_eq!(
        claim.record().unwrap().unwrap().room.as_deref(),
        Some(a_room.as_str())
    );

    // #527's ownership ruling overturns the old join: B signs in and is told nothing — the
    // file was claimed by A, unfinished or not, and it never moves into B's room nor is B
    // asked about it. The file waits, untouched, for A.
    let claim = install.claim();
    assert!(
        matches!(claim.start(&b), Start::Nothing),
        "the second account is never handed the claimed file"
    );
    assert!(
        install.legacy().exists(),
        "the claimed file is never moved out from under the first account"
    );
    assert!(
        !install.room_file(&room_of(&claim, &b)).exists(),
        "nothing in B's room"
    );
    assert_eq!(
        claim.record().unwrap().unwrap().room.as_deref(),
        Some(a_room.as_str()),
        "the record still names the first account's room"
    );
    // A's own next sign-in resumes the move and finishes it in A's own room.
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("A is asked again for its unlock")
    };
    let a_done = done_room(
        &locked
            .unlock(&claim, LegacyCredential::Pin("1357"))
            .unwrap()
            .claim(&claim),
    );
    assert_eq!(a_done, a_room);
    assert!(
        install.room_file(&a_room).exists() && !install.legacy().exists(),
        "the resumed move finishes in the first account's own room"
    );
}

// ---------------------------------------------------------------------------------------------- N2 windows

/// N2: cut between the copy and the verified removal; the resume sees the same
/// bytes under both names and finishes, with no offer.
#[test]
fn copy_window_finishes_the_verified_unlink() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterLink);
    let claim = install.claim();
    let room = room_of(&claim, &who);
    assert!(
        install.legacy().exists() && install.room_file(&room).exists(),
        "both names"
    );
    assert_eq!(
        counts(&install.legacy()),
        counts(&install.room_file(&room)),
        "the unverified backup is logically the still-protected original"
    );
    match claim.start(&who) {
        Start::Finished(Outcome::Done { room: done, .. }) => assert_eq!(done, room),
        other => panic!("{other:?}"),
    }
    assert!(!install.legacy().exists());
    assert!(matches!(claim.start(&who), Start::Nothing), "no offer");
}

/// A room file left by the pre-atomic copy window is provably only a truncated prefix of the
/// legacy file: the resume restarts the copy instead of offering or opening the partial room.
#[test]
fn a_truncated_room_copy_from_the_old_window_is_copied_again() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("copy-restart");
    claim_cut_at(&install, &who, Cut::AfterCopyRecorded);
    let claim = install.claim();
    let room = room_of(&claim, &who);
    let room_file = install.room_file(&room);
    std::fs::create_dir_all(room_file.parent().unwrap()).unwrap();
    let before = counts(&install.legacy());
    let expected_len = std::fs::metadata(install.legacy()).unwrap().len();
    let source = std::fs::read(install.legacy()).unwrap();
    std::fs::write(&room_file, &source[..source.len() / 2]).unwrap();

    let outcome = match claim.start(&who) {
        Start::Ready(ready) => ready.claim(&claim),
        Start::Finished(outcome) => outcome,
        other => panic!("the truncated copy was not resumed: {other:?}"),
    };
    match outcome {
        Outcome::Done { room: done, .. } => assert_eq!(done, room),
        other => panic!("not done: {other:?}"),
    }
    assert_eq!(
        counts(&room_file)[..3],
        before[..3],
        "every row reached the room, so the partial file was not opened as data"
    );
    let parked = install
        .names(&format!("rooms/{room}"))
        .into_iter()
        .filter(|name| name.starts_with("bir_data.partial-"))
        .collect::<Vec<_>>();
    assert_eq!(
        parked.len(),
        1,
        "the partial prefix is parked, never deleted"
    );
    assert!(
        std::fs::metadata(&room_file).unwrap().len() > expected_len / 2,
        "the partial prefix itself was never published as the room"
    );
    assert!(!install.legacy().exists());
    assert_eq!(migrated_aside_names(&install).len(), 1);
}

/// N2: an empty room is never renamed out from under its opener. Whether the cut is before
/// or after the online backup, the resume copies the data into that same room path.
#[test]
fn empty_room_copy_window_keeps_the_same_room_path() {
    for point in [Cut::AfterRoomDir, Cut::AfterLink] {
        let install = Install::new();
        close(unlocked(&install));
        let who = account("b");
        let claim = install.claim();
        let room = room_of(&claim, &who);
        install.layout.create_room_dir(&room).unwrap();
        close(Database::open(install.room_file(&room)).unwrap());
        claim_cut_at(&install, &who, point);
        let claim = install.claim();
        match claim.start(&who) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: {other:?}"),
        };
        let names = install.names(&format!("rooms/{room}"));
        assert!(
            !names.iter().any(|name| name.starts_with("bir_data.empty-")),
            "{point:?}: no empty-room rename is made: {names:?}"
        );
        assert!(
            !files::room_is_empty(&install.room_file(&room)),
            "{point:?}: the data is in the same room path"
        );
        assert!(!install.legacy().exists());
        assert_eq!(migrated_aside_names(&install).len(), 1);
        let record = claim.record().unwrap().unwrap();
        assert!(
            record
                .legacy_aside_file
                .as_deref()
                .is_some_and(|name| name.starts_with("bir_data.migrated-")),
            "the record names the preserved original"
        );
    }
}

/// #1038: the session opens the empty room underneath the legacy-unlock page
/// (locked_legacy_target answers Target::Room), and it is still open when the correct
/// PIN's claim runs the move. The online backup copies into that file in place, so the
/// open room neither blocks the move nor needs a close/reopen transition.
#[test]
fn the_correct_pin_is_not_locked_out_by_the_open_empty_room() {
    let install = Install::new();
    close(solo(&install, Some("2468"), None));
    let who = account("b");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    install.layout.create_room_dir(&room).unwrap();
    let open_room = Database::open(install.room_file(&room)).unwrap();
    let outcome = claim_locked(&install, &who, LegacyCredential::Pin("2468"));
    drop(open_room);
    done_room(&outcome);
}

// ---------------------------------------------------------------------------------------------- run-time checks

/// Ruling 2: a room file whose hash is not the raw one is "moved, not opened": it is kept as it is (no fixups), the
/// zip is kept, and no empty room is offered.
#[test]
fn hash_check_failure_keeps_the_file_and_the_zip() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterRoomRow);
    let claim = install.claim();
    make_pre_backup_record(&claim);
    let room = room_of(&claim, &who);
    // Something wrote the moved file before the check.
    raw(
        &install.room_file(&room),
        "INSERT INTO settings (key, value) VALUES ('written', 'outside')",
        &[],
    );
    let changed = std::fs::read(install.room_file(&room)).unwrap();
    let zip_before = zips(&install);
    match claim.start(&who) {
        Start::Finished(Outcome::MovedNotOpened(moved)) => {
            assert_eq!(moved.reason, MovedNotOpenedReason::HashMismatch);
            assert!(
                moved
                    .message("<folder>")
                    .contains("a copy is saved in <folder>/backups")
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        std::fs::read(install.room_file(&room)).unwrap(),
        changed,
        "no fixup ran"
    );
    assert_eq!(zips(&install), zip_before);
    // Still that state at the next launch, and the zip still kept.
    assert!(matches!(
        claim.start(&who),
        Start::Finished(Outcome::MovedNotOpened(_))
    ));
    assert_eq!(
        claim.zip_due(Utc::now() + chrono::Duration::days(400)),
        Err(ZipKept::NotDone)
    );
}

/// Ruling 2: a failure at step 6 or its open check is "moved, not opened", not an empty room beside the data.
#[test]
fn step_6_failure_is_moved_not_opened_and_opens_no_empty_room() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterHashChecked);
    let claim = install.claim();
    let room = room_of(&claim, &who);
    // The moved file is damaged before step 6.
    let path = install.room_file(&room);
    let mut bytes = std::fs::read(&path).unwrap();
    let page = 4096.min(bytes.len() / 2);
    for byte in &mut bytes[page..] {
        *byte = 0xA5;
    }
    std::fs::write(&path, &bytes).unwrap();
    match claim.start(&who) {
        Start::Finished(Outcome::MovedNotOpened(moved)) => {
            assert_ne!(moved.reason, MovedNotOpenedReason::HashMismatch)
        }
        other => panic!("{other:?}"),
    }
    assert!(path.exists(), "the file stays in the room");
    let names = install.names(&format!("rooms/{room}"));
    assert!(names.contains(&"bir_data.db".to_string()));
    assert!(names.contains(&"bir_data.db.owner.lock".to_string()));
    assert_eq!(zips(&install).len(), 1, "the zip is kept inside the room");
    assert!(
        !install.legacy().exists(),
        "the proven original has left the live legacy path"
    );
    assert_eq!(
        migrated_aside_names(&install).len(),
        1,
        "and it remains preserved under its rename-aside name"
    );
}

// ---------------------------------------------------------------------------------------------- failures

/// M3: a transient failure says a copy is saved only once step 3 passed its check.
#[test]
fn transient_failure_says_copy_saved_only_after_step_3() {
    // Before step 3: the owner lock is held by another copy of the app.
    let install = Install::new();
    close(unlocked(&install));
    let foreign = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(crate::db::live_owner_lock_path(&install.legacy()))
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid descriptor.
        assert_eq!(
            unsafe { libc::flock(foreign.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        let claim = install.claim();
        match claim.start(&account("a")) {
            Start::Failed(Failure::Transient(transient)) => {
                assert_eq!(transient.cause, TransientCause::OwnerLockHeld);
                assert!(!transient.copy_saved);
                let words = transient.message("/data");
                assert_eq!(
                    words,
                    "Your tax profiles could not be moved to this account yet. Nothing was changed: they are still \
                     where they were."
                );
            }
            other => panic!("{other:?}"),
        }
    }
    drop(foreign);

    // After step 3: a reader holding the source open does not block SQLite's online backup.
    let claim = install.claim();
    let Start::Ready(ready) = claim.start(&account("a")) else {
        panic!("not ready")
    };
    let legacy = install.legacy();
    let holder = std::rc::Rc::new(std::cell::RefCell::new(None));
    let keep = holder.clone();
    at_point(Cut::AfterCopyRecorded, move || {
        let conn = Connection::open(&legacy).unwrap();
        conn.execute_batch("PRAGMA journal_mode = WAL; SELECT count(*) FROM settings;")
            .unwrap();
        *keep.borrow_mut() = Some(conn);
    });
    let outcome = ready.claim(&claim);
    assert!(
        matches!(outcome, Outcome::Done { .. }),
        "the online backup copies a live source: {outcome:?}"
    );
    #[cfg(not(windows))]
    {
        assert!(!install.legacy().exists(), "the proven original is aside");
        assert_eq!(migrated_aside_names(&install).len(), 1);
        drop(holder);
    }
    // Windows: SQLite opens its files without FILE_SHARE_DELETE, so a held file cannot be
    // renamed aside for anyone; the move still finishes — the proof is durable in the room
    // and the zip — and the next claim start sets the original aside once the holder lets go.
    #[cfg(windows)]
    {
        assert!(
            install.legacy().exists(),
            "the held original waits for the holder"
        );
        drop(holder);
        let finished = install.claim();
        let _ = finished.start(&account("a"));
        assert!(
            !install.legacy().exists(),
            "the aside finishes once the holder lets go"
        );
        assert_eq!(migrated_aside_names(&install).len(), 1);
    }
}

/// A `-wal` that keeps coming back stays transient, with its cause named, however often; never an empty room.
#[test]
fn recurring_wal_stays_transient_with_its_cause() {
    let install = Install::new();
    close(unlocked(&install));
    // Another program keeps the file open with its own connection.
    let other = Connection::open(install.legacy()).unwrap();
    other
        .execute_batch("PRAGMA journal_mode = WAL; SELECT count(*) FROM settings;")
        .unwrap();
    for round in 0..4 {
        let claim = install.claim();
        let outcome = match claim.start(&account("a")) {
            Start::Ready(ready) => ready.claim(&claim),
            Start::Failed(failure) => failure.into(),
            other => panic!("round {round}: {other:?}"),
        };
        match outcome {
            Outcome::Transient(transient) => {
                assert_eq!(
                    transient.cause,
                    TransientCause::WalReturned,
                    "round {round}"
                );
                assert!(
                    transient
                        .message("/data")
                        .contains("Another program has your tax profiles open")
                );
            }
            other => panic!("round {round}: {other:?}"),
        }
        assert!(install.legacy().exists());
        assert!(!install.layout.rooms_dir().exists(), "no room is opened");
    }
    drop(other);
    done_room(&claim_unlocked(&install, &account("a")));
}

/// M3: a permanent failure leaves the file exactly in place, records it, and does not run again by itself; the
/// account gets an empty room (the caller's) and the note on Home.
#[test]
fn permanent_failure_opens_an_empty_room_and_leaves_the_file() {
    let install = Install::new();
    close(unlocked(&install));
    // A schema newer than this build.
    raw(&install.legacy(), "PRAGMA user_version = 999", &[]);
    let before = install.legacy_bytes();
    let claim = install.claim();
    for _ in 0..2 {
        match claim.start(&account("a")) {
            Start::Failed(Failure::Permanent(permanent)) => {
                assert_eq!(permanent.reason, PermanentReason::NewerSchema);
                assert!(permanent.message().ends_with(
                    "They are still on this device, unchanged. Write to support@buwiz.com."
                ));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(install.legacy_bytes(), before, "left exactly in place");
    assert!(!install.layout.rooms_dir().exists());
    assert!(zips(&install).is_empty());
    assert!(matches!(
        claim.record().unwrap().unwrap().failure,
        Some(RecordedFailure::Permanent {
            reason: PermanentReason::NewerSchema,
            ..
        })
    ));
}

/// A painted-era encrypted file is permanent; an unversioned painted-era file claims.
#[test]
fn encrypted_painted_file_is_permanent() {
    let install = Install::new();
    let mut noise = vec![0u8; 8192];
    for (index, byte) in noise.iter_mut().enumerate() {
        *byte = (index * 7919 % 251) as u8;
    }
    std::fs::write(install.legacy(), &noise).unwrap();
    let claim = install.claim();
    match claim.start(&account("a")) {
        Start::Failed(Failure::Permanent(permanent)) => {
            assert_eq!(permanent.reason, PermanentReason::NotPlainSqlite)
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read(install.legacy()).unwrap(), noise);

    // Unversioned (user_version 0) with the app's tables: it claims.
    let install = Install::new();
    close(unlocked(&install));
    raw(&install.legacy(), "PRAGMA user_version = 0", &[]);
    let room = done_room(&claim_unlocked(&install, &account("a")));
    let db = Database::open(install.room_file(&room)).unwrap();
    assert!(db.get_profile_by_tin("12345678800000").unwrap().is_some());
}

// ---------------------------------------------------------------------------------------------- the zip

/// §A.3.8: one zip per raw file. A resume reuses it once re-checked, "Not mine" makes none, and a changed file gets
/// its own beside the first.
#[test]
fn one_zip_per_raw_file() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterCopyRecorded);
    assert_eq!(zips(&install).len(), 1);
    claim_cut_at(&install, &who, Cut::AfterCopyRecorded);
    assert_eq!(zips(&install).len(), 1, "the resume reuses it");
    // The file changes (the old version ran): its own zip, kept beside the first.
    let db = install.open_legacy();
    taxpayer(&db, "723456788", "Changed");
    close(db);
    done_room(&claim_unlocked(&install, &who));
    assert_eq!(zips(&install).len(), 2);
    for name in zips(&install) {
        assert!(name.starts_with(ZIP_PREFIX), "{name}");
    }
}

fn done_install() -> (Install, Claimant, RoomId) {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let room = done_room(&claim_unlocked(&install, &who));
    (install, who, room)
}

fn launch_on_days(claim: &LegacyClaim, from: NaiveDate, days: i64) {
    for day in 1..=days {
        claim
            .note_launch(from + chrono::Duration::days(day))
            .unwrap();
    }
}

/// §A.3.8, D42: the zip goes only after 30 days by the wall clock and launches on 5 distinct days.
#[test]
fn zip_needs_30_days_and_5_distinct_launch_days() {
    let (install, _who, room) = done_install();
    let claim = install.claim();
    claim.note_room_opened(&room).unwrap();
    let now = Utc::now();
    let today = chrono::Local::now().date_naive();
    // 31 days later, but only 4 launch days (the same day again does not count).
    launch_on_days(&claim, today, 4);
    claim
        .note_launch(today + chrono::Duration::days(2))
        .unwrap();
    assert_eq!(
        claim.zip_due(now + chrono::Duration::days(31)),
        Err(ZipKept::TooFewLaunchDays(4))
    );
    // A clock set forward: 5 days, but not 30 days.
    claim
        .note_launch(today + chrono::Duration::days(40))
        .unwrap();
    assert!(matches!(
        claim.zip_due(now + chrono::Duration::days(5)),
        Err(ZipKept::TooSoon { .. })
    ));
    // Both: it goes, and the deletion is recorded.
    let deleted = claim
        .delete_zip_if_due(now + chrono::Duration::days(31))
        .unwrap();
    assert_eq!(deleted.len(), 1);
    assert!(zips(&install).is_empty());
    assert!(claim.record().unwrap().unwrap().zip_deleted_at.is_some());
}

/// Ruling 2 and §A.3.8: the zip needs both run-time checks recorded, no failure state, no offer waiting, and the room
/// opened since.
#[test]
fn zip_deleted_only_after_both_runtime_checks_and_no_failure_state() {
    let later = Utc::now() + chrono::Duration::days(31);
    let today = chrono::Local::now().date_naive();

    // The room not opened since.
    let (install, _who, room) = done_install();
    let claim = install.claim();
    launch_on_days(&claim, today, 5);
    assert_eq!(claim.zip_due(later), Err(ZipKept::RoomNotOpened));
    claim.note_room_opened(&room).unwrap();
    assert!(claim.zip_due(later).is_ok());

    // A check missing.
    let mut record = claim.record().unwrap().unwrap();
    record.open_checked = false;
    claim.write_record(&record).unwrap();
    assert_eq!(claim.zip_due(later), Err(ZipKept::ChecksMissing));
    record.open_checked = true;
    record.hash_checked = false;
    claim.write_record(&record).unwrap();
    assert_eq!(claim.zip_due(later), Err(ZipKept::ChecksMissing));
    record.hash_checked = true;

    // A failure state.
    record.failure = Some(RecordedFailure::Transient {
        cause: TransientCause::Io,
        step: Step::Done,
        at: now_text(),
    });
    claim.write_record(&record).unwrap();
    assert_eq!(claim.zip_due(later), Err(ZipKept::FailureState));
    record.failure = None;
    claim.write_record(&record).unwrap();

    // An offered file waiting.
    close(install.open_legacy());
    assert_eq!(claim.zip_due(later), Err(ZipKept::OfferWaiting));
    std::fs::remove_file(install.legacy()).unwrap();
    assert_eq!(claim.delete_zip_if_due(later).unwrap().len(), 1);

    // And a claim that never finished keeps its zip for good.
    let install = Install::new();
    close(unlocked(&install));
    claim_cut_at(&install, &account("a"), Cut::AfterCopyRecorded);
    assert_eq!(install.claim().zip_due(later), Err(ZipKept::NotDone));
}

// ---------------------------------------------------------------------------------------------- the probe

/// The probe copies into `scratch/` under the device folder, never beside the file or in the OS temp folder, removes
/// it, and a copy left by a cut is swept at the next launch.
#[test]
fn probe_scratch_is_under_data_dir_and_swept() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let scratch = install.dir().join(SCRATCH_DIR);
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let during = seen.clone();
    let folder = scratch.clone();
    at_point(Cut::ProbeCopied, move || {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            during.borrow_mut().push(entry.path());
        }
    });
    let claim = install.claim();
    assert!(matches!(claim.start(&account("a")), Start::Locked(_)));
    let seen = seen.borrow().clone();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].starts_with(install.dir()),
        "under the device folder"
    );
    assert!(seen[0].join("bir_data.db").exists() || !seen[0].exists());
    assert!(
        install.names(SCRATCH_DIR).is_empty(),
        "removed after the probe"
    );

    // A probe cut short leaves its copy; the launch sweep removes it.
    std::fs::create_dir_all(scratch.join("probe-1-1")).unwrap();
    std::fs::write(scratch.join("probe-1-1").join("bir_data.db"), b"copy").unwrap();
    claim.sweep();
    assert!(install.names(SCRATCH_DIR).is_empty());
}

fn add_repairable_index(db: &Database) -> i64 {
    db.conn
        .execute_batch(
            "CREATE TABLE index_damage_probe(v TEXT NOT NULL);
             CREATE INDEX index_damage_probe_v ON index_damage_probe(v);",
        )
        .unwrap();
    for index in 0..200 {
        db.conn
            .execute(
                "INSERT INTO index_damage_probe(v) VALUES (?1)",
                rusqlite::params![format!("value-{index:04}")],
            )
            .unwrap();
    }
    db.conn
        .query_row(
            "SELECT rootpage FROM sqlite_master WHERE name = 'index_damage_probe_v'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

fn damage_one_index_entry(path: &std::path::Path, index_rootpage: i64) {
    let mut bytes = std::fs::read(path).unwrap();
    let page_size = 4096_usize;
    let offset = (index_rootpage as usize - 1) * page_size + 1025;
    bytes[offset] ^= 1;
    std::fs::write(path, bytes).unwrap();
}

/// #1055: the probe's quick check is enough for its credential answer. The one full
/// integrity check belongs to the move; damage isolated to derived indexes is repaired
/// there rather than misread as a permanently damaged file the old app survived.
#[test]
fn index_only_damage_is_repaired_by_the_moves_one_integrity_check() {
    files::reset_integrity_checks_for_test();
    let install = Install::new();
    let db = unlocked(&install);
    let index_rootpage = add_repairable_index(&db);
    close(db);
    damage_one_index_entry(&install.legacy(), index_rootpage);
    {
        let conn = rusqlite::Connection::open(install.legacy()).unwrap();
        let quick: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap();
        let integrity: Vec<String> = conn
            .prepare("PRAGMA integrity_check")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(quick, "ok", "the fixture is index-only damage");
        assert_ne!(
            integrity,
            ["ok"],
            "the fixture must fail a full integrity check"
        );
    }

    assert_eq!(
        probe_legacy(&install.layout).unwrap(),
        LegacyProbe::Unlocked,
        "index-only damage is not the probe's permanent-damage answer"
    );
    let who = account("a");
    let outcome = claim_unlocked(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(
        files::integrity_checks_for_test(),
        1,
        "the probe does not repeat the full check; the move runs it once"
    );
    let conn = rusqlite::Connection::open(install.room_file(&room)).unwrap();
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(integrity, "ok", "the moved copy's indexes were rebuilt");
    let rows: i64 = conn
        .query_row("SELECT count(*) FROM index_damage_probe", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(rows, 200);
}

/// X2: A3a's legacy mode stops at the probe: a locked file answers Locked with its kinds, and nothing is written.
#[test]
fn the_probe_alone_writes_nothing() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let before = install.legacy_bytes();
    assert_eq!(
        probe_legacy(&install.layout).unwrap(),
        LegacyProbe::Locked(CredentialKinds {
            pin: true,
            authenticator: true,
            recovery_key: true
        })
    );
    assert_eq!(install.legacy_bytes(), before);
    assert!(install.claim().record().unwrap().is_none());
    let empty = Install::new();
    assert_eq!(probe_legacy(&empty.layout).unwrap(), LegacyProbe::NoFile);
    close(unlocked(&empty));
    assert_eq!(probe_legacy(&empty.layout).unwrap(), LegacyProbe::Unlocked);
}

// ---------------------------------------------------------------------------------------------- step 6

/// Step 6: the fixups in the room file and in `device.db`, and the room row.
#[test]
fn the_fixups_and_the_room_row() {
    let install = Install::new();
    let db = helpdesk(&install, "1357", None);
    db.set_setting("buwiz_server_url", "https://old.example")
        .unwrap();
    db.set_setting("theme_preference", "Dark").unwrap();
    db.set_setting("log_retention_days", "30").unwrap();
    close(db);
    std::fs::write(
        install.dir().join("bir_data.safety-1700000000.db"),
        b"an import safety copy",
    )
    .unwrap();
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .unwrap()
        .with_owner_pin_phc("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA".into());
    let room = done_room(&ready.claim(&claim));
    let room_file = install.room_file(&room);
    assert_eq!(setting_of(&room_file, "buwiz_server_url"), None);
    assert_eq!(
        setting_of(&room_file, HAND_TO_CLIENTS_SETTING).as_deref(),
        Some("on")
    );
    assert!(
        setting_of(&room_file, "app_lock_pin_hash").is_some(),
        "old lock keys stay"
    );
    let store = claim.store();
    assert_eq!(
        store.setting("theme_preference").unwrap().as_deref(),
        Some("Dark")
    );
    assert_eq!(
        store.setting("log_retention_days").unwrap().as_deref(),
        Some("30")
    );
    let pin: Option<String> = store
        .conn()
        .query_row(
            "SELECT pin_phc FROM owner_lock WHERE room_id = ?1",
            [room.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(pin.unwrap().starts_with("$argon2id$"));
    let rows = store.rooms().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].from_legacy);
    assert_eq!(rows[0].user_id, "owner");
    assert!(
        install
            .dir()
            .join("rooms")
            .join(room.as_str())
            .join("bir_data.safety-1700000000.db")
            .exists()
    );
    assert!(!install.dir().join("bir_data.safety-1700000000.db").exists());
    let record = claim.record().unwrap().unwrap();
    assert!(record.hash_checked && record.open_checked);
    assert_eq!(record.step, Step::Done);
    assert_eq!(
        record.owner_pin_phc, None,
        "the PIN's hash lives in owner_lock only"
    );

    // Solo: the switch is off; no typed PIN: owner_lock with no PIN, so Set PIN follows.
    let install = Install::new();
    close(solo(&install, None, None));
    let claim = install.claim();
    let room = done_room(&claim_unlocked(&install, &account("solo")));
    assert_eq!(
        setting_of(&install.room_file(&room), HAND_TO_CLIENTS_SETTING).as_deref(),
        Some("off")
    );
    let pin: Option<String> = claim
        .store()
        .conn()
        .query_row(
            "SELECT pin_phc FROM owner_lock WHERE room_id = ?1",
            [room.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(pin, None);
}

/// Every cut point, as a kill or a power cut after its fsync: the next launch reaches the same end state.
#[test]
fn a_cut_at_every_step_resumes_to_the_same_end() {
    let reference = {
        let install = Install::new();
        close(solo(&install, None, None));
        let room = done_room(&claim_unlocked(&install, &account("a")));
        counts(&install.room_file(&room))
    };
    for point in [
        Cut::AfterUnlockRecorded,
        Cut::AfterZipWritten,
        Cut::AfterCopyRecorded,
        Cut::AfterRoomDir,
        Cut::AfterLink,
        Cut::AfterUnlink,
        Cut::AfterSafetyFiles,
        Cut::AfterMoveRecorded,
        Cut::AfterRoomRow,
        Cut::AfterHashChecked,
        Cut::AfterFixups,
        Cut::AfterOpenChecked,
    ] {
        let install = Install::new();
        close(solo(&install, None, None));
        let who = account("a");
        claim_cut_at(&install, &who, point);
        let claim = install.claim();
        let room = match claim.start(&who) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: {other:?}"),
        };
        assert_eq!(counts(&install.room_file(&room)), reference, "{point:?}");
        assert!(!install.legacy().exists(), "{point:?}");
        assert_eq!(zips(&install).len(), 1, "{point:?}: one zip");
        assert_eq!(
            claim.record().unwrap().unwrap().step,
            Step::Done,
            "{point:?}"
        );
    }
}

/// #527 box 41: every step a move can stop at, followed by the SECOND account signing in
/// next. One coherent owner at the end — the taxpayers exactly once across both rooms, never
/// lost, never duplicated — no legacy file left behind, and the first account's later start
/// never resurrects or errors the claim.
#[test]
fn a_cut_at_every_step_then_a_second_account_signs_in() {
    for point in [
        Cut::AfterUnlockRecorded,
        Cut::AfterZipWritten,
        Cut::AfterCopyRecorded,
        Cut::AfterRoomDir,
        Cut::AfterLink,
        Cut::AfterUnlink,
        Cut::AfterSafetyFiles,
        Cut::AfterMoveRecorded,
        Cut::AfterRoomRow,
        Cut::AfterHashChecked,
        Cut::AfterFixups,
        Cut::AfterOpenChecked,
    ] {
        let install = Install::new();
        close(solo(&install, None, None));
        let (a, b) = (account("a"), account("b"));
        claim_cut_at(&install, &a, point);
        let a_room = room_of(&install.claim(), &a);
        let b_room = room_of(&install.claim(), &b);
        // B signs in next and runs whatever the claim asks of it to the end.
        let linked = matches!(
            point,
            Cut::AfterLink
                | Cut::AfterUnlink
                | Cut::AfterSafetyFiles
                | Cut::AfterMoveRecorded
                | Cut::AfterRoomRow
                | Cut::AfterHashChecked
                | Cut::AfterFixups
                | Cut::AfterOpenChecked
        );
        let claim = install.claim();
        let b_start = claim.start(&b);
        if linked {
            match b_start {
                Start::Ready(ready) => {
                    done_room(&ready.claim(&claim));
                }
                Start::Finished(_) | Start::Nothing | Start::NotHere(_) => {}
                other => panic!("{point:?}: B's start: {other:?}"),
            }
        } else {
            // The decided rule: once the first account has claimed the file — even unfinished,
            // even before the link step — the second account's sign-in never takes it. B's
            // start is Nothing (its own empty room), the legacy file lies untouched.
            assert!(
                matches!(b_start, Start::Nothing),
                "{point:?}: the second account is never handed the claimed file, got {b_start:?}"
            );
            assert!(
                install.legacy().exists(),
                "{point:?}: the claimed file is never moved out from under the first account"
            );
        }
        let owner_in = |room: &RoomId| -> i64 {
            let file = install.room_file(room);
            if !file.exists() {
                return 0;
            }
            let conn =
                Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .unwrap();
            conn.query_row(
                "SELECT count(*) FROM taxpayers WHERE tin_root = '123456788'",
                [],
                |row| row.get(0),
            )
            .unwrap()
        };
        // Exactly once across every place the data can be — the two rooms and, while the
        // move is unfinished, the claimed legacy file itself.
        let owner_in_legacy = || -> i64 {
            let file = install.legacy();
            if !file.exists() {
                return 0;
            }
            Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM taxpayers WHERE tin_root = '123456788'",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let total = owner_in(&a_room) + owner_in(&b_room) + owner_in_legacy();
        assert_eq!(
            total,
            1,
            "{point:?}: the owner is exactly once across both rooms and the claimed file (a: {}, b: {}, file: {})",
            owner_in(&a_room),
            owner_in(&b_room),
            owner_in_legacy()
        );
        // The direction is decided, not accidental. Once the file is linked into the first
        // account's room the finish — whoever is signed in — ends in the first account's room
        // and the second's never holds it. Before the link the file is still the first
        // account's claim, unfinished: the second account's start is told nothing, takes
        // nothing, and the first account's own resume completes it.
        if linked {
            assert_eq!(
                owner_in(&a_room),
                1,
                "{point:?}: linked into the first account's room, the finish is there"
            );
            assert_eq!(
                owner_in(&b_room),
                0,
                "{point:?}: the second account's room never holds the first account's rows"
            );
        } else {
            assert_eq!(
                owner_in(&b_room),
                0,
                "{point:?}: the first account's rows never land in the second account's room"
            );
            assert_eq!(
                owner_in(&a_room),
                0,
                "{point:?}: the move is unfinished, nothing in the first account's room yet"
            );
            assert_eq!(
                owner_in_legacy(),
                1,
                "{point:?}: the rows wait in the first account's claimed file, untouched"
            );
        }
        // The first account's own later start resumes its move and finishes it — never an
        // error, never a duplication — and the rows end in the first account's room.
        let claim = install.claim();
        match claim.start(&a) {
            Start::Ready(ready) => {
                done_room(&ready.claim(&claim));
            }
            Start::Finished(_) | Start::Nothing | Start::NotHere(_) | Start::Locked(_) => {}
            other => panic!("{point:?}: A's later start: {other:?}"),
        }
        let after_total = owner_in(&a_room) + owner_in(&b_room) + owner_in_legacy();
        assert_eq!(
            after_total, 1,
            "{point:?}: after A's later start the owner is still exactly once"
        );
        assert_eq!(
            owner_in(&a_room),
            1,
            "{point:?}: the resumed move finishes in the first account's own room"
        );
        assert_eq!(
            owner_in(&b_room),
            0,
            "{point:?}: the second account's room never holds the rows, even after the resume"
        );
    }
}

/// #527 box 41, the idle variant: the second account only looks — it never runs the claim —
/// and the first account signs back in. Its move resumes for it and finishes in its room,
/// untouched by the second account's presence.
#[test]
fn a_cut_at_every_step_second_account_idle_first_account_resumes() {
    let reference = {
        let install = Install::new();
        close(solo(&install, None, None));
        let room = done_room(&claim_unlocked(&install, &account("a")));
        counts(&install.room_file(&room))
    };
    for point in [
        Cut::AfterUnlockRecorded,
        Cut::AfterZipWritten,
        Cut::AfterCopyRecorded,
        Cut::AfterRoomDir,
        Cut::AfterLink,
        Cut::AfterUnlink,
        Cut::AfterSafetyFiles,
        Cut::AfterMoveRecorded,
        Cut::AfterRoomRow,
        Cut::AfterHashChecked,
        Cut::AfterFixups,
        Cut::AfterOpenChecked,
    ] {
        let install = Install::new();
        close(solo(&install, None, None));
        let (a, b) = (account("a"), account("b"));
        claim_cut_at(&install, &a, point);
        let a_room = room_of(&install.claim(), &a);
        // B signs in and closes without touching the claim: no start, no claim — the app
        // simply opened and closed. (A start by B that finishes a linked move silently is
        // the other test; here nothing of B's runs at all.)
        let _ = &b;
        // A signs back in: its move resumes and finishes in ITS room with every row.
        let claim = install.claim();
        let room = match claim.start(&a) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: {other:?}"),
        };
        assert_eq!(room, a_room, "{point:?}: it is the first account's room");
        assert_eq!(
            counts(&install.room_file(&room)),
            reference,
            "{point:?}: every row"
        );
        assert!(!install.legacy().exists(), "{point:?}");
    }
}

/// #527 box 41, the aside step: a cut after the first account's empty room file is set aside
/// is still BEFORE the link — the legacy file is unclaimed device data at its path, so the
/// second account's claim takes it, exactly as the decided pre-link semantics say. The first
/// account's live room file never gains the rows; its set-aside empty file is untouched.
#[test]
fn a_cut_after_the_empty_aside_then_a_second_account_signs_in() {
    let install = Install::new();
    close(solo(&install, None, None));
    let (a, b) = (account("a"), account("b"));
    let claim = install.claim();
    let a_room = room_of(&claim, &a);
    install.layout.create_room_dir(&a_room).unwrap();
    close(Database::open(install.room_file(&a_room)).unwrap());
    claim_cut_at(&install, &a, Cut::AfterRoomDir);
    // The decided rule: B signs in next and is told nothing — the file was claimed by the
    // first account even though the cut came before the link. Nothing is taken, nothing read.
    let claim = install.claim();
    let b_start = claim.start(&b);
    assert!(
        matches!(b_start, Start::Nothing),
        "the second account is never handed the claimed file, got {b_start:?}"
    );
    assert!(
        install.legacy().exists(),
        "the claimed file is never moved out from under the first account"
    );
    let b_room = room_of(&install.claim(), &b);
    let b_file = install.room_file(&b_room);
    let in_b: i64 = if b_file.exists() {
        Connection::open_with_flags(&b_file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM taxpayers WHERE tin_root = '123456788'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    } else {
        0
    };
    assert_eq!(
        in_b, 0,
        "the first account's rows never land in the second account's room"
    );
    let names = install.names(&format!("rooms/{a_room}"));
    assert!(
        !names.iter().any(|name| name.starts_with("bir_data.empty-")),
        "the empty room is never renamed out from under its opener: {names:?}"
    );
    // The first account's own later start resumes the move and finishes it in its own room.
    let claim = install.claim();
    match claim.start(&a) {
        Start::Ready(ready) => {
            done_room(&ready.claim(&claim));
        }
        Start::Finished(_) | Start::Nothing | Start::NotHere(_) | Start::Locked(_) => {}
        other => panic!("A's later start: {other:?}"),
    }
    let a_file = install.room_file(&a_room);
    let in_a: i64 = if a_file.exists() {
        Connection::open_with_flags(&a_file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM taxpayers WHERE tin_root = '123456788'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    } else {
        0
    };
    assert_eq!(
        in_a, 1,
        "the resumed move finishes in the first account's own room"
    );
}

/// #521 (1): a move cut off before its safety-files step, resumed on the next launch, still
/// moves the safety files beside the old database into the room — they are part of the data.
#[test]
fn a_resumed_move_still_moves_the_safety_files() {
    for point in [Cut::AfterRoomDir, Cut::AfterLink, Cut::AfterUnlink] {
        let install = Install::new();
        close(solo(&install, None, None));
        std::fs::write(
            install.dir().join("bir_data.safety-1700000000.db"),
            b"an import safety copy",
        )
        .unwrap();
        let who = account("a");
        claim_cut_at(&install, &who, point);
        let claim = install.claim();
        let room = match claim.start(&who) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: {other:?}"),
        };
        assert!(
            install
                .dir()
                .join("rooms")
                .join(room.as_str())
                .join("bir_data.safety-1700000000.db")
                .exists(),
            "{point:?}: the safety file moved into the room"
        );
        assert!(
            !install.dir().join("bir_data.safety-1700000000.db").exists(),
            "{point:?}: nothing left beside the old database"
        );
    }
}

use rusqlite::Connection;

// ---------------------------------------------------------------------------------------------- review 1

/// C1 (review of A2): a record that names a room but never moved its file never finishes on that room's own later
/// file. A's claim is cut after its copy, the legacy file goes, and A then has a room of its own with data: the next
/// launches leave that room exactly as it is (no from_legacy row, no "moved, not opened"), and the record is closed.
#[test]
fn a_stale_record_never_finishes_on_the_accounts_own_room() {
    for closed_first in [true, false] {
        let install = Install::new();
        close(unlocked(&install));
        let a = account("a");
        claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
        // The legacy file goes: moved by hand, or taken by another account's offer.
        std::fs::rename(install.legacy(), install.dir().join("moved-away.db")).unwrap();
        let claim = install.claim();
        if closed_first {
            assert!(matches!(claim.start(&a), Start::Nothing));
            assert_eq!(claim.record().unwrap().unwrap().step, Step::Closed);
        }
        // A gets a room of its own and adds data to it.
        let room = room_of(&claim, &a);
        install.layout.create_room_dir(&room).unwrap();
        let own = Database::open(install.room_file(&room)).unwrap();
        taxpayer(&own, "923456788", "A's own");
        close(own);
        let before = std::fs::read(install.room_file(&room)).unwrap();
        for _ in 0..2 {
            match claim.start(&a) {
                Start::Nothing => {}
                other => panic!("closed first {closed_first}: {other:?}"),
            }
        }
        assert_eq!(
            std::fs::read(install.room_file(&room)).unwrap(),
            before,
            "closed first {closed_first}"
        );
        let record = claim.record().unwrap().unwrap();
        assert_eq!(record.step, Step::Closed, "closed first {closed_first}");
        assert_eq!(record.failure, None, "closed first {closed_first}");
        assert!(
            claim.store().rooms().unwrap().is_empty(),
            "no from_legacy row"
        );
    }
}

/// C2 (review of A2): after a cut between the link and the unlink, another process (an older eBIRForms,
/// bir-headless) may open bir_data.db before this one starts. The resume unlinks the legacy name only under the
/// A reader does not stop the online-backup resume: SQLite copies live sources. A foreign owner
/// lock still keeps the resume transient, with both the old file and the room copy kept.
#[test]
fn the_backup_window_resume_copies_live_sources_but_waits_for_the_owner_lock() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterLink);
    let claim = install.claim();
    let room = room_of(&claim, &who);

    let other = Connection::open(install.legacy()).unwrap();
    other
        .execute_batch("PRAGMA journal_mode = WAL; SELECT count(*) FROM settings;")
        .unwrap();
    match claim.start(&who) {
        Start::Finished(Outcome::Done { room: done, .. }) => assert_eq!(done, room),
        other => panic!("a live source must not block the online backup: {other:?}"),
    }
    drop(other);
    #[cfg(not(windows))]
    {
        assert!(!install.legacy().exists());
        assert_eq!(migrated_aside_names(&install).len(), 1);
    }
    // Windows: the held file cannot be renamed aside while it is open (no FILE_SHARE_DELETE);
    // the next claim start finishes the aside once the holder has let go.
    #[cfg(windows)]
    {
        let finished = install.claim();
        let _ = finished.start(&who);
        assert!(
            !install.legacy().exists(),
            "the aside finishes once the holder lets go"
        );
        assert_eq!(migrated_aside_names(&install).len(), 1);
    }

    // The owner lock is still the cross-process boundary.
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    claim_cut_at(&install, &who, Cut::AfterLink);
    let claim = install.claim();
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let foreign = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(crate::db::live_owner_lock_path(&install.legacy()))
            .unwrap();
        assert_eq!(
            unsafe { libc::flock(foreign.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        match claim.start(&who) {
            Start::Failed(Failure::Transient(transient)) => {
                assert_eq!(transient.cause, TransientCause::OwnerLockHeld)
            }
            other => panic!("{other:?}"),
        }
        assert!(install.legacy().exists() && install.room_file(&room_of(&claim, &who)).exists());
        drop(foreign);
    }
    match claim.start(&who) {
        Start::Finished(Outcome::Done { .. }) => {}
        other => panic!("{other:?}"),
    }
}

/// B1 (#1040 review): a room with any durable state is not "empty" merely because it has
/// no profile. Settings, inbox credentials, calendar links and jobs make it non-pristine;
/// the legacy file is offered for the merge path instead of overwriting that room in place.
#[test]
fn a_room_with_any_state_is_offered_not_overwritten() {
    for (name, write) in [
        (
            "settings",
            "INSERT INTO settings (key, value) VALUES ('fixture.setting', 'kept')",
        ),
        (
            "inbox",
            "INSERT INTO inbox_oauth_tokens (email, imap_user, refresh_token, updated_at) VALUES ('inbox@example.test', 'inbox@example.test', 'fixture-token', '2026-01-01T00:00:00Z')",
        ),
        (
            "calendar",
            "INSERT INTO profile_calendar_links (profile_tin, google_calendar_id, calendar_name) VALUES ('12345678800000', 'fixture-calendar', 'Fixture calendar')",
        ),
        (
            "jobs",
            "INSERT INTO job_queue (name) VALUES ('fixture-job')",
        ),
    ] {
        let install = Install::new();
        close(unlocked(&install));
        let who = account("a");
        let claim = install.claim();
        let room = room_of(&claim, &who);
        install.layout.create_room_dir(&room).unwrap();
        let room_file = install.room_file(&room);
        let db = Database::open(&room_file).unwrap();
        if name != "calendar" {
            db.conn.execute_batch(write).unwrap();
        }
        close(db);
        if name == "calendar" {
            // A calendar row can outlive the profile it once belonged to when an old or
            // externally repaired database has foreign keys off. Even that orphan is
            // durable room state, so the claim must never overwrite it.
            let conn = Connection::open(&room_file).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
            conn.execute_batch(write).unwrap();
        }
        let before = std::fs::read(&room_file).unwrap();
        let started = claim.start(&who);
        assert!(
            matches!(started, Start::Offer(_)),
            "{name}: a non-pristine room must use the merge offer, got {started:?}"
        );
        assert!(
            install.legacy().exists(),
            "{name}: the legacy file is untouched"
        );
        assert_eq!(
            std::fs::read(&room_file).unwrap(),
            before,
            "{name}: the room is byte for byte unchanged, never overwritten"
        );
    }
}

/// B2 (#1040 review): after step 4's verification settles the copy proof, a worker row
/// written into the room is not a hash mismatch. The finish never re-proves the live room;
/// it keeps the copied legacy rows and the concurrent row.
#[test]
fn a_concurrent_write_after_the_settled_copy_never_locks_out_the_owner() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    let room_file = install.room_file(&room);
    at_point(Cut::AfterUnlink, move || {
        // Another handle, as the room worker would use: the legacy file is already
        // aside, while the old finish still had its live-room re-proof ahead of it.
        let (written, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let conn = Connection::open(&room_file).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('worker.after-copy', 'kept')",
                [],
            )
            .unwrap();
            written.send(()).unwrap();
        });
        wait.recv().unwrap();
    });
    let outcome = claim_unlocked(&install, &who);
    assert!(
        matches!(outcome, Outcome::Done { .. }),
        "the settled copy must finish despite the worker row: {outcome:?}"
    );
    let room_file = install.room_file(&room);
    let conn = Connection::open(&room_file).unwrap();
    let worker_row: i64 = conn
        .query_row(
            "SELECT count(*) FROM settings WHERE key = 'worker.after-copy'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(worker_row, 1, "the concurrent row survived the move");
    assert_eq!(
        counts(&room_file)[..3],
        counts(
            migrated_aside_paths(&install)
                .first()
                .expect("the migrated original is aside")
        )[..3],
        "the legacy rows are still the moved rows"
    );
}

/// A legacy database whose page size differs from the open WAL room is normalised through
/// a scratch `VACUUM INTO`: the original bytes stay untouched and the first backup succeeds.
#[test]
fn a_non_4096_legacy_page_size_is_copied_into_the_wal_room() {
    let install = Install::new();
    close(unlocked(&install));
    {
        let conn = Connection::open(install.legacy()).unwrap();
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal_mode, "delete");
        conn.pragma_update(None, "page_size", 8192_i64).unwrap();
        conn.execute_batch("VACUUM").unwrap();
        let page_size: i64 = conn
            .query_row("PRAGMA page_size", [], |row| row.get(0))
            .unwrap();
        assert_eq!(page_size, 8192);
    }
    let source_before = std::fs::read(install.legacy()).unwrap();
    let who = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    install.layout.create_room_dir(&room).unwrap();
    close(Database::open(install.room_file(&room)).unwrap());
    let outcome = claim_unlocked(&install, &who);
    assert!(
        matches!(outcome, Outcome::Done { .. }),
        "the non-4096 source must be handled: {outcome:?}"
    );
    let aside = migrated_aside_names(&install);
    assert_eq!(
        aside.len(),
        1,
        "the original is renamed aside, never altered in place"
    );
    assert_eq!(
        std::fs::read(migrated_aside_paths(&install).first().unwrap()).unwrap(),
        source_before,
        "the aside keeps the original non-4096 bytes exactly"
    );
    let conn = Connection::open(install.room_file(&room)).unwrap();
    let room_page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |row| row.get(0))
        .unwrap();
    assert_eq!(room_page_size, 4096);
}

/// A destination write lock that never clears makes the online backup answer a transient
/// Busy state, never a torn copy or a permanent lock-out; once the writer leaves, retry completes.
#[test]
fn a_busy_room_backup_is_transient_and_retries() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    install.layout.create_room_dir(&room).unwrap();
    close(Database::open(install.room_file(&room)).unwrap());
    let room_file = install.room_file(&room);
    let mut blocker = Connection::open(&room_file).unwrap();
    blocker
        .busy_timeout(std::time::Duration::from_millis(1))
        .unwrap();
    let transaction = blocker.transaction().unwrap();
    transaction
        .execute(
            "INSERT INTO settings (key, value) VALUES ('busy.fixture', 'held')",
            [],
        )
        .unwrap();
    BACKUP_BUSY_LIMIT_MS.with(|limit| limit.set(Some(20)));
    let outcome = claim_unlocked(&install, &who);
    BACKUP_BUSY_LIMIT_MS.with(|limit| limit.set(None));
    match outcome {
        Outcome::Transient(transient) => {
            assert_eq!(transient.cause, TransientCause::WalReturned);
            assert!(transient.copy_saved);
        }
        other => panic!("a busy destination must be transient: {other:?}"),
    }
    assert!(install.legacy().exists(), "nothing moved while Busy");
    transaction.rollback().unwrap();
    drop(blocker);
    let outcome = claim_unlocked(&install, &who);
    assert!(
        matches!(outcome, Outcome::Done { .. }),
        "the retry after the writer leaves must finish: {outcome:?}"
    );
}

/// #1055: the room's owner lock is already held before SQLite's online backup may overwrite
/// the room file. Another process must see that boundary at the first durable step of the move,
/// not only after the copy is finished.
#[test]
fn the_room_owner_lock_is_held_before_the_overwrite() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &who);
    let room_file = install.room_file(&room);
    let Start::Ready(ready) = claim.start(&who) else {
        panic!("not ready")
    };
    let observed = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = observed.clone();
    at_point(Cut::AfterRoomDir, move || {
        seen.set(Some(foreign_lock_free(&room_file)))
    });
    done_room(&ready.claim(&claim));
    assert_eq!(
        observed.get(),
        Some(false),
        "the room owner lock must be held before the overwrite"
    );
}

/// #1055: the backup loop is bounded even when every step reports More. A large source needs
/// more than one step; with the test's zero budget the move must end transiently instead of
/// looping as though progress alone made the loop unbounded.
#[test]
fn the_backup_loop_has_a_deadline_even_while_pages_copy() {
    let install = Install::new();
    let db = unlocked(&install);
    db.conn
        .execute_batch(
            "CREATE TABLE backup_padding(v BLOB NOT NULL);
             INSERT INTO backup_padding(v) VALUES (randomblob(900000));",
        )
        .unwrap();
    close(db);
    BACKUP_TIME_LIMIT_MS.with(|limit| limit.set(Some(0)));
    let outcome = claim_unlocked(&install, &account("a"));
    BACKUP_TIME_LIMIT_MS.with(|limit| limit.set(None));
    match outcome {
        Outcome::Transient(transient) => {
            assert_eq!(transient.cause, TransientCause::WalReturned);
            assert!(transient.copy_saved);
        }
        other => panic!("an unbounded backup must not complete under a zero budget: {other:?}"),
    }
    assert!(install.legacy().exists(), "the original stays in place");
}

/// #1055: a table whose name merely matches the sqlite wildcard shape is user content. Only
/// SQLite's own sqlite_ prefix is internal, with the LIKE escape made explicit.
#[test]
fn room_is_empty_does_not_hide_user_tables_behind_the_sqlite_wildcard() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("room.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sqliteXshield(v TEXT NOT NULL);
         INSERT INTO sqliteXshield(v) VALUES ('kept');",
    )
    .unwrap();
    drop(conn);
    assert!(
        !files::room_is_empty(&path),
        "sqliteXshield is user data, not SQLite's internal prefix"
    );
}

/// #1055: the move's non-empty-room guard has a direct test at the in-place backup boundary:
/// the backup is never started and the room bytes are untouched.
#[test]
fn the_non_empty_room_guard_runs_before_the_in_place_backup() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let claim = install.claim();
    let room_id = room_of(&claim, &who);
    let claim_room = claim.claim_room(&who).unwrap();
    let copy = match files::raw_safety_copy(&install.layout, &claim_room, &install.legacy()) {
        Ok(copy) => copy,
        Err(_) => panic!("the safety copy failed"),
    };
    install.layout.create_room_dir(&room_id).unwrap();
    let room_file = install.room_file(&room_id);
    let room = Database::open(&room_file).unwrap();
    taxpayer(&room, "923456788", "A's own");
    close(room);
    let before = std::fs::read(&room_file).unwrap();
    let mut verified = false;
    let mut mark_verified = || {
        verified = true;
        Ok(())
    };
    let error = match files::move_into_room(
        &install.layout,
        &install.legacy(),
        &room_id,
        &copy,
        false,
        &mut mark_verified,
    ) {
        Err(error) => error,
        Ok(_) => panic!("the non-empty room was overwritten"),
    };
    assert_eq!(error.cause, TransientCause::RoomFileTaken);
    assert!(!verified, "the copy gate never ran");
    assert_eq!(std::fs::read(&room_file).unwrap(), before);
}

/// #1055: the logical proof is not just schema plus row counts. Updating a value without
/// changing any count is still a different database and must restart the copy decision.
#[test]
fn copy_proof_sees_same_count_value_changes() {
    let install = Install::new();
    let db = unlocked(&install);
    db.conn
        .execute(
            "INSERT INTO settings (key, value) VALUES ('proof.fixture', 'before')",
            [],
        )
        .unwrap();
    close(db);
    let before = files::copy_proof_of(&install.legacy(), false).unwrap();
    let conn = Connection::open(install.legacy()).unwrap();
    conn.execute(
        "UPDATE settings SET value = 'after' WHERE key = 'proof.fixture'",
        [],
    )
    .unwrap();
    drop(conn);
    let after = files::copy_proof_of(&install.legacy(), false).unwrap();
    assert_ne!(before, after, "a same-count value change is copy evidence");
}

/// C3 (review of A2): a full disk at any step is transient (Try again), never "moved, not opened" for this build; the
/// next launch finishes the claim with every row.
#[test]
fn a_full_disk_at_each_step_is_transient() {
    for point in [
        Inject::Zip,
        Inject::Link,
        Inject::Open,
        Inject::Fixups,
        Inject::DeviceRows,
        Inject::OpenCheck,
    ] {
        let install = Install::new();
        close(unlocked(&install));
        let before = counts(&install.legacy());
        let who = account("a");
        let claim = install.claim();
        let Start::Ready(ready) = claim.start(&who) else {
            panic!("{point:?}: not ready")
        };
        INJECT_AT.with(|at| at.set(Some(point)));
        let outcome = ready.claim(&claim);
        INJECT_AT.with(|at| at.set(None));
        match outcome {
            Outcome::Transient(transient) => {
                assert_eq!(transient.cause, TransientCause::DiskFull, "{point:?}")
            }
            other => panic!("{point:?}: {other:?}"),
        }
        let room = match claim.start(&who) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: the next launch: {other:?}"),
        };
        assert_eq!(
            counts(&install.room_file(&room))[..3],
            before[..3],
            "{point:?}"
        );
        assert!(!install.legacy().exists(), "{point:?}");
    }
}

/// C4 (review of A2): the owner lock is re-entrant within a process, so it keeps out only other processes. Two claims
/// in one process (the launch resume and the sign-in call) never overlap: the second waits (transient), and the launch
/// sweep leaves a running claim's files alone.
#[test]
fn two_claims_in_one_process_never_overlap() {
    let install = Install::new();
    close(unlocked(&install));
    let who = account("a");
    let first = install.claim();
    let Start::Ready(ready) = first.start(&who) else {
        panic!("not ready")
    };
    let second = install.claim();
    match second.start(&who) {
        Start::Failed(Failure::Transient(transient)) => {
            assert_eq!(transient.cause, TransientCause::ClaimInProgress)
        }
        other => panic!("the second claim ran beside the first: {other:?}"),
    }
    let scratch = install
        .dir()
        .join(SCRATCH_DIR)
        .join("probe-of-the-running-claim");
    std::fs::create_dir_all(&scratch).unwrap();
    second.sweep();
    assert!(scratch.exists(), "the sweep waits for the running claim");
    done_room(&ready.claim(&first));
    assert!(matches!(second.start(&who), Start::Nothing));
    second.sweep();
    assert!(!scratch.exists());
}

/// C5 (review of A2): every try at the legacy unlock is counted in device.db (`pin_attempts('', 'legacy')`, B1's
/// limiter): after 6 wrong ones a wait runs, during which even the right PIN does not open the file, and the count
/// survives a relaunch.
#[test]
fn the_legacy_unlock_is_limited() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let who = account("a");
    let claim = install.claim();
    let Start::Locked(mut locked) = claim.start(&who) else {
        panic!("not locked")
    };
    for (index, wrong) in ["0000", "0001", "0002", "0003", "0004", "0005"]
        .iter()
        .enumerate()
    {
        let refused = locked
            .unlock(&claim, LegacyCredential::Pin(wrong))
            .unwrap_err();
        let wait_started = if index == 5 {
            Some(std::time::Duration::from_secs(60))
        } else {
            None
        };
        assert_eq!(refused.reason(), &RefusedReason::Wrong { wait_started });
        locked = refused.into_inner();
    }
    let refused = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .expect_err("the right PIN during the wait");
    assert!(matches!(refused.reason(), RefusedReason::Waiting(_)));
    // The authenticator code and the recovery key count against the same wait.
    let refused = refused
        .into_inner()
        .unlock(
            &claim,
            LegacyCredential::AuthenticatorCode(&totp_code(TOTP_SECRET)),
        )
        .expect_err("a right code during the wait");
    assert!(matches!(refused.reason(), RefusedReason::Waiting(_)));
    drop(refused);
    assert!(install.legacy().exists());
    // Another launch: the wait is still running.
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let refused = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .expect_err("the count survives a relaunch");
    assert!(matches!(refused.reason(), RefusedReason::Waiting(_)));
}

/// C8 (review of A2): a symlinked bir_data.db is a permanent failure at the probe; the link and its target are left
/// as they are.
#[cfg(unix)]
#[test]
fn a_symlinked_legacy_file_is_never_claimed() {
    let install = Install::new();
    let elsewhere = install.dir().join("elsewhere.db");
    let db = Database::open(&elsewhere).unwrap();
    taxpayer(&db, "123456788", "Behind A Link");
    close(db);
    std::os::unix::fs::symlink("elsewhere.db", install.legacy()).unwrap();
    let target = std::fs::read(&elsewhere).unwrap();
    let claim = install.claim();
    match claim.start(&account("a")) {
        Start::Failed(Failure::Permanent(permanent)) => {
            assert_eq!(permanent.reason, PermanentReason::Symlink)
        }
        other => panic!("{other:?}"),
    }
    assert!(
        std::fs::symlink_metadata(install.legacy())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(&elsewhere).unwrap(), target);
    assert!(!install.layout.rooms_dir().exists());
}

/// C9 (review of A2): the owner PIN's hash is never in a `Debug` print of the token or the record.
#[test]
fn the_owner_pin_hash_is_never_printed() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&account("a")) else {
        panic!("not locked")
    };
    let phc = "$argon2id$v=19$m=19456,t=2,p=1$c2VjcmV0c2FsdA$c2VjcmV0aGFzaA";
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .unwrap()
        .with_owner_pin_phc(phc.into());
    assert!(!format!("{ready:?}").contains("c2VjcmV0"), "{ready:?}");
    let record = Record {
        owner_pin_phc: Some(PinPhc(phc.into())),
        ..Record::default()
    };
    assert!(!format!("{record:?}").contains("c2VjcmV0"));
    assert!(
        serde_json::to_string(&record).unwrap().contains(phc),
        "stored as it is"
    );
}

/// N1 (delta review of A2): ext4 and f2fs reuse freed inode numbers. A's claim is cut after its copy, the legacy file
/// is deleted, and A's new room file gets the freed inode, so its identity matches the recorded one: the room is still
/// never finished on, because it is not byte for byte the raw file.
#[test]
fn a_reused_inode_never_finishes_on_the_accounts_own_room() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
    // The inode fallback exists only for pre-backup records, before copy proofs were
    // recorded. Keep this test in that shape; otherwise it never reaches the path it names.
    make_pre_backup_record(&install.claim());
    std::fs::remove_file(install.legacy()).unwrap();
    let claim = install.claim();
    let room = room_of(&claim, &a);
    install.layout.create_room_dir(&room).unwrap();
    let own = Database::open(install.room_file(&room)).unwrap();
    taxpayer(&own, "923456788", "A's own");
    close(own);
    let before = std::fs::read(install.room_file(&room)).unwrap();
    SAME_ID.with(|same| same.set(true));
    let started = claim.start(&a);
    SAME_ID.with(|same| same.set(false));
    assert!(matches!(started, Start::Nothing), "{started:?}");
    assert_eq!(std::fs::read(install.room_file(&room)).unwrap(), before);
    let record = claim.record().unwrap().unwrap();
    assert_eq!(record.step, Step::Closed);
    assert_eq!(record.failure, None);
}

/// N1/N4: a foreign claimant's transient error in the link window is still definitive for the
/// account asking now, and the error it can carry leaks nothing about the other account's copy.
#[test]
fn a_foreign_transient_in_the_link_window_is_definitive_and_neutral() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterLink);
    // B's sign-in is another process after the cut: the process-local definitive set starts empty.
    clear_started_for_test(install.layout.device_dir());
    INJECT_AT.with(|at| at.set(Some(Inject::Link)));
    let claim = install.claim();
    let b = account("b");
    assert!(
        !claim_started_this_session(install.layout.device_dir()),
        "the folder began this test already definitive"
    );
    match claim.start(&b) {
        Start::Failed(Failure::Transient(transient)) => {
            assert!(
                !transient.copy_saved,
                "B was told a copy of A's data was saved"
            );
            assert_eq!(
                transient.detail, "the account could not be opened just now",
                "the non-claimant detail is not neutral"
            );
        }
        other => panic!("not transient: {other:?}"),
    }
    assert!(
        claim_started_this_session(install.layout.device_dir()),
        "A's unfinished move kept the folder non-definitive for B"
    );
}

/// PLAN §A.8 reviewer pass, M1: a read error in the Copied window (an EIO, a sharing violation) is transient,
/// never a permanent close: the record stays at Copied, and a later run with the error gone finishes the move.
#[test]
fn a_read_error_at_the_room_check_is_transient_not_closed() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
    let claim = install.claim();
    make_pre_backup_record(&claim);
    let room = room_of(&claim, &a);
    install.layout.create_room_dir(&room).unwrap();
    // A move the record never learned of: the legacy file is the room file now.
    std::fs::rename(install.legacy(), install.room_file(&room)).unwrap();
    ROOM_CHECK_ERR.with(|err| err.set(true));
    let started = claim.start(&a);
    assert!(
        matches!(started, Start::Failed(Failure::Transient(_))),
        "not transient: {started:?}"
    );
    let record = claim.record().unwrap().unwrap();
    assert_eq!(record.step, Step::Copied, "the record must stay at Copied");
    assert!(
        !matches!(record.step, Step::Closed),
        "a read error must never close the claim"
    );
    let finished = claim.start(&a);
    assert!(
        matches!(finished, Start::Finished(Outcome::Done { .. })),
        "the move does not finish once the error is gone: {finished:?}"
    );
}

/// PLAN §A.8 reviewer pass, L1: a kill or a dropped ReadyClaim between the used mark's write and the Unlocked
/// record must not hide the computer login for the rest of that claim: the next start() offers it again.
#[test]
fn computer_login_offered_again_when_the_unlock_died_before_the_record() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(locked.offers_computer_login(&claim), "offered first");
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .unwrap();
    // The kill window: the mark is written, the Unlocked record never is.
    drop(ready);
    assert!(
        claim.os_login_used().unwrap(),
        "the mark was written at the unlock"
    );
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "the computer login must be offered again: the claim it was spent in never began"
    );
}

// ------------------------------------------------------------------------- T1: the used-mark clears, one test each

fn write_used_mark(claim: &LegacyClaim) {
    claim
        .set_migration_value(OS_LOGIN_USED_KEY, &now_text())
        .unwrap();
    assert!(claim.os_login_used().unwrap(), "the mark is set");
}

/// T1: the used mark is gone after the claim closes (nothing to claim).
#[test]
fn the_used_mark_is_cleared_at_closed() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
    std::fs::remove_file(install.legacy()).unwrap();
    let claim = install.claim();
    write_used_mark(&claim);
    let started = claim.start(&a);
    assert!(matches!(started, Start::Nothing), "{started:?}");
    assert_eq!(claim.record().unwrap().unwrap().step, Step::Closed);
    assert!(
        !claim.os_login_used().unwrap(),
        "the used mark is cleared at Closed"
    );
}

/// T1: the used mark is gone after clear_permanent.
#[test]
fn the_used_mark_is_cleared_in_clear_permanent() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
    let claim = install.claim();
    claim
        .record_permanent(&Permanent {
            reason: PermanentReason::NotPlainSqlite,
            detail: "a test's permanent failure".into(),
        })
        .unwrap();
    write_used_mark(&claim);
    claim.clear_permanent().unwrap();
    assert!(
        !claim.os_login_used().unwrap(),
        "the used mark is cleared in clear_permanent"
    );
}

/// T1: the used mark is gone after record_permanent.
#[test]
fn the_used_mark_is_cleared_in_record_permanent() {
    let install = Install::new();
    close(unlocked(&install));
    let claim = install.claim();
    write_used_mark(&claim);
    claim
        .record_permanent(&Permanent {
            reason: PermanentReason::NotPlainSqlite,
            detail: "a test's permanent failure".into(),
        })
        .unwrap();
    assert!(
        !claim.os_login_used().unwrap(),
        "the used mark is cleared in record_permanent"
    );
}

/// R1: a room's database is never opened before the claim's start() ran in this session — a migration or a
/// checkpoint would change the bytes the move's hash check still needs. The open is refused before start(),
/// the claim then still finishes, and the open is allowed after.
#[test]
fn a_room_open_is_refused_before_start_and_the_claim_still_finishes() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &a);
    install.layout.create_room_dir(&room).unwrap();
    let before = open_room_guarded(&install.layout, &room);
    assert!(
        before.is_err(),
        "the room opened before the claim's start() ran"
    );
    let outcome = claim_unlocked(&install, &a);
    assert_eq!(done_room(&outcome), room);
    open_room_guarded(&install.layout, &room).expect("the room opens once the claim ran");
}

/// A kill while the safety zip is written is not a one-way busy page: the next launch offers the
/// old credential again, and entering it completes the move. The partial zip is removed and the
/// whole copy is written again under the room.
#[test]
fn a_reunlock_after_a_zip_cut_completes_the_move() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let a = account("a");
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterZipWritten);
    assert!(
        install.legacy().exists(),
        "nothing was lost at the legacy path"
    );
    let original = std::fs::read(install.legacy()).unwrap();
    let outcome = claim_locked(&install, &a, LegacyCredential::Pin("1357"));
    let room = done_room(&outcome);
    assert!(install.room_file(&room).is_file());
    assert!(!install.legacy().exists(), "the proven original is aside");
    assert!(
        original_bytes_are_preserved_somewhere(&install, &original),
        "the proven original is kept somewhere safe"
    );
}

/// A kill in the room-copy window likewise needs the old credential once more (the move was not
/// proven); that one answer must restart the copy and finish rather than wait forever.
#[test]
fn a_reunlock_after_a_room_copy_cut_completes_the_move() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let a = account("a");
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterCopyRecorded);
    assert!(
        install.legacy().exists(),
        "nothing was lost at the legacy path"
    );
    let original = std::fs::read(install.legacy()).unwrap();
    let outcome = claim_locked(&install, &a, LegacyCredential::Pin("1357"));
    let room = done_room(&outcome);
    assert!(install.room_file(&room).is_file());
    assert!(!install.legacy().exists(), "the proven original is aside");
    assert!(
        original_bytes_are_preserved_somewhere(&install, &original),
        "the proven original is kept somewhere safe"
    );
}

/// The session-shaped half of the copy retry: a truncated partial at the room path is parked
/// before any room open, so the relaunch can open a clean room and the repeated credential can
/// finish. Before this, the partial itself was opened as the room and the retry never completed.
#[test]
fn a_truncated_room_copy_is_parked_before_the_retry_opens_the_room() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let a = account("a");
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterCopyRecorded);
    let claim = install.claim();
    let room = room_of(&claim, &a);
    let room_file = install.room_file(&room);
    install.layout.create_room_dir(&room).unwrap();
    let legacy_bytes = std::fs::read(install.legacy()).unwrap();
    std::fs::write(&room_file, &legacy_bytes[..100]).unwrap();

    let started = claim.start(&a);
    assert!(
        matches!(started, Start::Locked(_)),
        "the retry must still ask the old credential: {started:?}"
    );
    drop(started);
    assert!(
        !room_file.exists(),
        "the partial copy stayed at the room path to be opened as the room"
    );
    let parked = std::fs::read_dir(install.layout.room_dir(&room))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("bir_data.partial-")
        })
        .count();
    assert_eq!(parked, 1, "the partial copy is preserved aside");
    drop(
        crate::db::Database::open(&room_file)
            .expect("the retry opens a clean room before the legacy credential"),
    );

    let outcome = claim_locked(&install, &a, LegacyCredential::Pin("1357"));
    assert_eq!(done_room(&outcome), room);
    assert!(!install.legacy().exists(), "the proven original is aside");
}

/// #1067: online-backup output is not a byte prefix of the source (pages can still be in the
/// room WAL), so the byte-prefix check alone never recognises the real kill shape. The durable
/// Copied step marks it as this claim's copy output: after the correct PIN is proved again, it is
/// parked, never mistaken for room data, and the copy restarts.
#[test]
fn a_non_prefix_online_backup_partial_is_parked_and_the_copy_restarts() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let a = account("a");
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterCopyRecorded);
    let claim = install.claim();
    let room = room_of(&claim, &a);
    let room_file = install.room_file(&room);
    install.layout.create_room_dir(&room).unwrap();
    std::fs::write(&room_file, b"sqlite backup output, not a byte prefix").unwrap();

    let Start::Locked(locked) = claim.start(&a) else {
        panic!("the interrupted copy did not ask for its credential again")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .expect("the correct PIN resumes the interrupted copy");
    let outcome = ready.claim(&claim);
    assert_eq!(done_room(&outcome), room);
    assert!(!install.legacy().exists(), "the proven original is aside");
    let parked = std::fs::read_dir(install.layout.room_dir(&room))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("bir_data.partial-")
        })
        .count();
    assert_eq!(parked, 1, "the non-prefix copy output is preserved aside");
}

/// Which PIN belongs to whom after a help-desk move: the legacy administrator PIN typed at the
/// legacy unlock is the room owner PIN; it is not a client taxpayer PIN. The client taxpayer PIN
/// is copied with that taxpayer and stays client-scoped, so typing the owner PIN at a taxpayer
/// sign-in is correctly rejected while the client's own PIN remains present for that client.
#[test]
fn after_a_helpdesk_move_the_admin_pin_is_the_owner_pin_and_client_pins_stay_client_scoped() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .expect("the legacy administrator PIN opens the file")
        .with_owner_pin_phc(crate::pin::hash("1357").unwrap());
    let outcome = ready.claim(&claim);
    let room = done_room(&outcome);
    let store = crate::rooms::DeviceStoreRef::File(install.layout.clone());
    let now = crate::boot_clock::read();
    assert_eq!(
        crate::owner_lock::verify_owner_pin(&store, &room, "1357", &now).unwrap(),
        crate::owner_lock::Attempt::Matched,
        "the legacy administrator PIN opens the owner lock after the move"
    );
    assert!(
        matches!(
            crate::owner_lock::verify_owner_pin(&store, &room, "5000", &now).unwrap(),
            crate::owner_lock::Attempt::Missed { .. }
        ),
        "a client taxpayer PIN is not the owner PIN"
    );
    let conn = Connection::open(install.room_file(&room)).unwrap();
    let client_hash: Option<String> = conn
        .query_row(
            "SELECT pin_hash FROM taxpayers WHERE tin_root = '423456788'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        client_hash.is_some(),
        "the first client taxpayer's own PIN is still stored with that client"
    );
}

// ------------------------------------------------- the untyped credentials never survive the claim

/// Drive a locked help-desk claim with `credential` and cut it at `point`, the way a kill leaves it.
fn claim_cut_with(
    install: &Install,
    who: &Claimant,
    credential: LegacyCredential<'static>,
    point: Cut,
) {
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(who) else {
        panic!("not locked")
    };
    let ready = match locked.unlock(&claim, credential) {
        Ok(ready) => ready,
        Err(refused) => panic!("refused: {:?}", refused.reason()),
    };
    CUT_AT.with(|at| at.set(Some(point)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(result.is_err(), "the claim was not cut at {point:?}");
}

fn room_setting(install: &Install, room: &RoomId, key: &str) -> Option<String> {
    let db = crate::db::Database::open(install.room_file(room)).unwrap();
    let value = db.get_setting(key).unwrap();
    db.close().unwrap();
    value
}

fn owner_pin_of(install: &Install, room: &RoomId) -> bool {
    let store = crate::rooms::DeviceStoreRef::File(install.layout.clone());
    crate::owner_lock::owner_lock(&store, room)
        .unwrap()
        .and_then(|lock| lock.pin_phc)
        .is_some()
}

/// Resume the killed claim the way the next launch does: start() itself finishes the move.
fn resume_finished(install: &Install, who: &Claimant) -> Outcome {
    let claim = install.claim();
    match claim.start(who) {
        Start::Finished(outcome) => outcome,
        other => panic!("the resume did not finish the killed claim: {other:?}"),
    }
}

/// (1) A recovery-key claim killed after the copy, resumed at the next launch: the admin PIN and
/// the authenticator the person never typed are gone, no owner PIN was written — the next page is
/// Set a PIN, never a ghost lock asking for 1357.
#[test]
fn a_recovery_key_claim_resumed_after_a_copy_cut_retires_the_untyped_credentials() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"),
        Cut::AfterLink,
    );
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(
        room_setting(&install, &room, "app_lock_pin_hash"),
        None,
        "the admin PIN the person never typed does not survive the claim"
    );
    assert_eq!(
        room_setting(&install, &room, "app_totp_secret"),
        None,
        "nor the authenticator"
    );
    assert!(
        !owner_pin_of(&install, &room),
        "no owner PIN either: the next page is Set a PIN for this device"
    );
}

/// (2) The same kill after the rename: the resume owns even more of the finish, same end state.
#[test]
fn a_recovery_key_claim_resumed_after_the_rename_retires_the_untyped_credentials() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"),
        Cut::AfterMoveRecorded,
    );
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(room_setting(&install, &room, "app_lock_pin_hash"), None);
    assert_eq!(room_setting(&install, &room, "app_totp_secret"), None);
    assert!(!owner_pin_of(&install, &room));
}

/// (3) The duplicate completion: the move already finished at the resume, and the person's
/// retyped key meets Start::Finished — the end state is the same and nothing breaks.
#[test]
fn a_duplicate_completion_after_the_resume_changes_nothing() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"),
        Cut::AfterLink,
    );
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    let claim = install.claim();
    let _ = claim.start(&who);
    assert_eq!(room_setting(&install, &room, "app_lock_pin_hash"), None);
    assert_eq!(room_setting(&install, &room, "app_totp_secret"), None);
}

/// (4) A PIN claim resumed after a kill: the PIN is adopted as the owner PIN exactly as today,
/// and the authenticator — never typed — is retired.
#[test]
fn a_pin_claim_resumed_after_a_cut_adopts_the_pin_and_retires_the_authenticator() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::Pin("1357"))
        .expect("the pin opens")
        .with_owner_pin_phc(crate::pin::hash("1357").unwrap());
    CUT_AT.with(|at| at.set(Some(Cut::AfterLink)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| ready.claim(&claim)));
    CUT_AT.with(|at| at.set(None));
    assert!(result.is_err(), "the claim was not cut");
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert!(
        owner_pin_of(&install, &room),
        "the typed PIN is adopted as the owner PIN exactly as today"
    );
    assert_eq!(
        room_setting(&install, &room, "app_totp_secret"),
        None,
        "the authenticator the person never typed is retired"
    );
    assert!(
        room_setting(&install, &room, "app_lock_pin_hash").is_some(),
        "the PIN the person typed stays a credential of the room, as the rule says"
    );
}

/// (5) An authenticator claim: BOTH credentials go — the authenticator is retired always, also
/// when it was the one typed (the branch-secret trap: a kept secret can be one the person does not
/// hold). The next page is Set a PIN.
#[test]
fn an_authenticator_claim_retires_both_credentials() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::AuthenticatorCode(Box::leak(totp_code(TOTP_SECRET).into_boxed_str())),
        Cut::AfterLink,
    );
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(
        room_setting(&install, &room, "app_lock_pin_hash"),
        None,
        "the PIN the person never typed is gone"
    );
    assert_eq!(
        room_setting(&install, &room, "app_totp_secret"),
        None,
        "the authenticator is retired even though it was typed: the next page is Set a PIN"
    );
}

/// (power-cut) The room writes of step 6 must be durable before the record may advance: the room
/// runs at synchronous = NORMAL, so without the step's own FULL commit and checkpoint a power cut
/// after the record passes step 6 loses the retire for good. Red on the un-fixed tree: no
/// checkpoint runs in the finish at all.
#[test]
fn step_six_checkpoints_the_room_before_the_record_advances() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    let before = super::FIXUP_CHECKPOINTS_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst);
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"))
        .unwrap();
    let outcome = ready.claim(&claim);
    done_room(&outcome);
    let after = super::FIXUP_CHECKPOINTS_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        after > before,
        "step 6 never checkpoints the room: a power cut after the record passes it loses the retire"
    );
}

/// (power-cut, the order) The durability step sits ahead of BOTH the record's advance and the
/// restored-rows marker's unlink: an injected failure of the checkpoint leaves the marker in
/// place — so the next worker launch repeats the demotion — and the record is never Done.
#[test]
fn a_failed_checkpoint_leaves_the_marker_and_the_record_not_done() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"))
        .unwrap();
    INJECT_AT.with(|at| at.set(Some(Inject::Checkpoint)));
    let outcome = ready.claim(&claim);
    match outcome {
        Outcome::Transient(_) => {}
        other => panic!("a failed durability step is never Done: {other:?}"),
    }
    let record = claim.record().unwrap().unwrap();
    assert_ne!(
        record.step,
        Step::Done,
        "the record did not advance past a failed durability step"
    );
    let room = crate::rooms::RoomId::parse(&record.room.clone().unwrap_or_default()).unwrap();
    assert!(
        crate::restore_guard::restored_rows_pending(&install.room_file(&room)),
        "the marker survives a failed checkpoint: the demotion is repeated at the next worker launch"
    );
    // The hold released, the resume checkpoints, finishes and NOW the marker may go.
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert!(
        !crate::restore_guard::restored_rows_pending(&install.room_file(&room)),
        "after the durable finish the marker is cleared"
    );
}

/// (6) A record written before this rule — no unlocked_by — retires NOTHING and fails nothing:
/// an older build's claim in flight finishes exactly as it always did.
#[test]
fn a_record_without_unlocked_by_retires_nothing() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"),
        Cut::AfterLink,
    );
    let claim = install.claim();
    let mut record = claim.record().unwrap().unwrap();
    record.unlocked_by = None;
    claim.write_record(&record).unwrap();
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert!(
        room_setting(&install, &room, "app_lock_pin_hash").is_some(),
        "an old record retires nothing"
    );
    assert!(
        room_setting(&install, &room, "app_totp_secret").is_some(),
        "nothing fails either"
    );
}

/// (7) SIGN-OUT DURING THE BLOCKING CLAIM: the host-side retirement this replaces died with the
/// session (its database handle wants a signed-in account), so the same unlucky person was stuck
/// again. The core finish holds the room database itself and never asks who is signed in: the
/// move finishes — here by the resume, exactly where a sign-out's lost answer lands — and the
/// untyped credentials are retired all the same. The end state the next sign-in meets: no owner
/// PIN, no legacy credential of any kind — Set a PIN, never the old one.
#[test]
fn a_claim_whose_session_died_mid_move_still_retires_the_untyped_credentials() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    claim_cut_with(
        &install,
        &who,
        LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"),
        Cut::AfterLink,
    );
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(room_setting(&install, &room, "app_lock_pin_hash"), None);
    assert_eq!(room_setting(&install, &room, "app_totp_secret"), None);
    assert!(
        !owner_pin_of(&install, &room),
        "the next sign-in meets Set a PIN: no credential of any kind is left"
    );
}

/// (a, attacker's finding 2) A "Just me" file can carry a different authenticator secret on each
/// branch profile of the same taxpayer, and the probe accepts ANY of them. Opened by the secret of
/// a branch the migration does not keep, a kept root authenticator would be one the person does not
/// hold — the lock-out again. The rule now: the authenticator retires ALWAYS, so after the finish
/// there is no authenticator on the root and no owner PIN: the next page is Set a PIN.
#[test]
fn a_branch_authenticator_claim_leaves_no_authenticator_on_the_root() {
    let install = Install::new();
    close(solo(&install, None, Some(TOTP_SECRET)));
    // An older build left a DIFFERENT authenticator on a branch profile of the same owner.
    const BRANCH_SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXQ";
    raw(
        &install.legacy(),
        "INSERT INTO profiles (tin, data_json)
         SELECT '12345678800001', json_set(data_json, '$.totp_secret', ?1) FROM profiles
         WHERE tin = '12345678800000'",
        &[&BRANCH_SECRET],
    );
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(
            &claim,
            LegacyCredential::AuthenticatorCode(Box::leak(
                totp_code(BRANCH_SECRET).into_boxed_str(),
            )),
        )
        .expect("the branch secret opens the file: the probe accepts any same-root secret");
    let outcome = ready.claim(&claim);
    let room = done_room(&outcome);
    let db = crate::db::Database::open(install.room_file(&room)).unwrap();
    let credentials = db.taxpayer_credentials("123456788").unwrap();
    db.close().unwrap();
    assert_eq!(
        credentials.totp_secret, None,
        "no authenticator survives an authenticator claim, even the typed one"
    );
    assert!(
        !owner_pin_of(&install, &room),
        "no owner PIN either: the next page is Set a PIN"
    );
}

/// (b, attacker's finding 1) A retire that cannot write must never become a permanent lock-out:
/// the outcome is transient, the record is NOT Done — and the resume at the next start retries
/// the retire and finishes. The room is never recorded Done with an untyped credential in it.
#[test]
fn a_failed_retire_is_transient_and_the_resume_retries_it() {
    let install = Install::new();
    close(helpdesk(&install, "1357", Some("ABCD-EFGH-JKMN-PQRS")));
    let who = account("owner");
    let claim = install.claim();
    let Start::Locked(locked) = claim.start(&who) else {
        panic!("not locked")
    };
    let ready = locked
        .unlock(&claim, LegacyCredential::RecoveryKey("ABCD-EFGH-JKMN-PQRS"))
        .unwrap();
    INJECT_AT.with(|at| at.set(Some(Inject::Retire)));
    let outcome = ready.claim(&claim);
    match outcome {
        Outcome::Transient(_) => {}
        other => panic!("a failed retire is never Done: {other:?}"),
    }
    let record = claim.record().unwrap().unwrap();
    assert_ne!(
        record.step,
        Step::Done,
        "the room is never recorded Done with an untyped legacy credential still in it"
    );
    // The hold released, the resume through start() retires and finishes.
    let outcome = resume_finished(&install, &who);
    let room = done_room(&outcome);
    assert_eq!(room_setting(&install, &room, "app_lock_pin_hash"), None);
    assert_eq!(room_setting(&install, &room, "app_totp_secret"), None);
}

// ------------------------------------------------------------------------- L1, the orchestrator's ruling

/// The mark protects nothing and can strand a person: after a kill during the copy (the record is
/// at Unlocked, no failure), the resume needs a new unlock — and the button must be offered.
#[test]
fn a_cut_at_unlocked_offers_the_computer_login_again() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    // A kill during the copy: the record got to Unlocked, no failure, the legacy file in place.
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterCopyRecorded);
    let mut record = claim.record().unwrap().unwrap();
    record.step = Step::Unlocked;
    claim.write_record(&record).unwrap();
    write_used_mark(&claim);
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "the button stayed hidden after a kill during the copy"
    );
    locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .expect("the computer login opens the resume");
}

/// After a kill before the move (the record at Copied, the legacy file present), the resume needs
/// a new unlock — and the button must be offered.
#[test]
fn a_cut_at_copied_with_the_legacy_file_present_offers_the_computer_login_again() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    locked_claim_cut_at(&install, &a, "1357", Cut::AfterCopyRecorded);
    assert!(install.legacy().exists());
    write_used_mark(&claim);
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(
        locked.offers_computer_login(&claim),
        "the button stayed hidden after a kill before the move"
    );
    locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .expect("the computer login opens the resume");
}

/// The refusal that remains: a second use within one live claim, no start() between the uses. The
/// mark is written at the first use, and until the claim ends the button is not offered again.
#[test]
fn a_second_use_within_one_live_claim_is_refused() {
    let install = Install::new();
    close(helpdesk(&install, "1357", None));
    let claim = install.claim();
    let a = account("a");
    let Start::Locked(locked) = claim.start(&a) else {
        panic!("not locked")
    };
    assert!(locked.offers_computer_login(&claim), "offered first");
    let ready = locked
        .unlock(&claim, LegacyCredential::ComputerLogin { proven: true })
        .unwrap();
    // The claim is live: no start() since the use. The mark stands, so the page does not offer the
    // button again and the credential is refused while this claim lives.
    assert!(
        claim.os_login_used().unwrap(),
        "the mark must stand within the live claim"
    );
    assert!(
        !claim.offers_computer_login_standing(),
        "a second use within one live claim must be refused"
    );
    drop(ready);
}

/// #7: the guard these tests open rooms through IS the production rule — the evidence half too,
/// not the started half alone. A definitive start already ran in this session; a move then cut at
/// Copied (the record naming the room, the hash evidence still at stake) refuses the open.
#[test]
fn the_test_guard_is_the_production_room_open_rule() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    // Cut after the online backup has written the room but before the proof is settled and the
    // original is renamed aside. The record is still Copied, the room matches its copy proof,
    // and opening it would put unchecked move evidence at stake.
    claim_cut_at(&install, &a, Cut::AfterLink);
    let claim = install.claim();
    let record = claim.record().unwrap().expect("the claim's record");
    assert_eq!(record.step, Step::Copied);
    let room = crate::rooms::RoomId::parse(
        record
            .room
            .as_deref()
            .expect("the copied record names the room"),
    )
    .unwrap();
    let refused = open_room_guarded(&install.layout, &room);
    assert!(
        refused.is_err(),
        "the production guard refuses a room whose move evidence is still at stake"
    );
}

// ------------------------------------------------------------------------- R1, the reviewer's holes

/// R1(a): a start() that answers a transient failure never opens the room of the record. In M1's
/// own case — the record at Copied, the legacy file gone, the room read failing — opening the room
/// would migrate its bytes and close the move unfinished: the open is refused.
#[test]
fn a_transient_room_check_does_not_open_the_room() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterCopyRecorded);
    let claim = install.claim();
    make_pre_backup_record(&claim);
    let room = room_of(&claim, &a);
    install.layout.create_room_dir(&room).unwrap();
    std::fs::rename(install.legacy(), install.room_file(&room)).unwrap();
    // The cut claim ran in a previous session — a kill: this session has answered nothing yet.
    crate::legacy_claim::clear_started_for_test(install.layout.device_dir());
    ROOM_CHECK_ERR.with(|err| err.set(true));
    let started = claim.start(&a);
    assert!(
        matches!(started, Start::Failed(Failure::Transient(_))),
        "not transient: {started:?}"
    );
    assert!(
        !crate::legacy_claim::claim_started_this_session(install.layout.device_dir()),
        "a transient answer must not open the room"
    );
    let refused = std::panic::catch_unwind(|| open_room_guarded(&install.layout, &room));
    match refused {
        Ok(result) => assert!(result.is_err(), "the room opened after a transient answer"),
        Err(_) => {} // a panic is a refusal too, either way the room did not open
    }
    // The error gone, the claim finishes — and now the room opens.
    let finished = claim.start(&a);
    assert!(
        matches!(finished, Start::Finished(Outcome::Done { .. })),
        "{finished:?}"
    );
    open_room_guarded(&install.layout, &room)
        .expect("the room opens once the claim has a definitive answer");
}

/// R1(d): the set's key is canonical — a device folder reached through a symlinked parent is the
/// same folder, so the owner is never refused their own room.
#[cfg(unix)]
#[test]
fn a_symlinked_device_folder_is_the_same_for_the_guard() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_unlocked(&install, &a);
    assert!(crate::legacy_claim::claim_started_this_session(
        install.layout.device_dir()
    ));
    // The same folder through a symlinked parent.
    let link = install.dir().parent().unwrap().join("a3a-linked-data");
    std::os::unix::fs::symlink(install.dir(), &link).unwrap();
    assert!(
        crate::legacy_claim::claim_started_this_session(&link),
        "the symlinked path is not the same folder for the guard"
    );
    std::fs::remove_file(&link).unwrap();
}

/// R1(b): the guard sits at the choke point every room open in the app passes — `open_live_database`
/// behind `app_database_path` — not only in `open_room_guarded`. An open through the app's real path
/// before start() is refused; once the claim has run, the same open goes through.
#[test]
fn the_apps_real_open_path_is_refused_before_start() {
    let _turn = crate::db::room_path_test_turn();
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &a);
    install.layout.create_room_dir(&room).unwrap();
    crate::db::set_open_room_database(Some(install.room_file(&room)));
    let before = std::panic::catch_unwind(crate::db::open_live_database);
    crate::db::set_open_room_database(None);
    match before {
        Ok(result) => assert!(
            result.is_err(),
            "the room opened through the app's real path before start() ran"
        ),
        Err(_) => {} // the debug_assert fired: refused either way
    }
    claim_unlocked(&install, &a);
    crate::db::set_open_room_database(Some(install.room_file(&room)));
    let after = crate::db::open_live_database();
    crate::db::set_open_room_database(None);
    after.expect("the room opens through the app's real path once the claim ran");
}

/// The widened guard (the orchestrator's ruling): a record at Moved but not yet HashChecked — step 7's
/// hash evidence is still at stake — refuses the room open through the app's real path, even though
/// start() ran to a definitive answer in this session.
#[test]
fn a_room_cut_at_moved_refuses_the_open_through_the_apps_path() {
    let _turn = crate::db::room_path_test_turn();
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    let claim = install.claim();
    let room = room_of(&claim, &a);
    claim_cut_at(&install, &a, Cut::AfterMoveRecorded);
    let record = claim.record().unwrap().expect("a record");
    assert_eq!(record.step, Step::Moved, "the cut did not land at Moved");
    // The started guard passes: start() answered Ready — definitive — in this session.
    assert!(crate::legacy_claim::claim_started_this_session(
        install.layout.device_dir()
    ));
    crate::db::set_open_room_database(Some(install.room_file(&room)));
    let refused = crate::db::open_live_database();
    crate::db::set_open_room_database(None);
    assert!(
        refused.is_err(),
        "the room opened while the record is at Moved with no hash check"
    );
}

/// Item 6 (the ruling): a start() that finishes into a transient outcome after the move is not a
/// definitive answer — the folder must not open rooms on its word alone.
#[test]
fn a_transient_finish_after_the_move_does_not_fill_the_started_set() {
    let install = Install::new();
    close(unlocked(&install));
    let a = account("a");
    claim_cut_at(&install, &a, Cut::AfterMoveRecorded);
    // The resume is a new session (the cut was the kill): nothing answered yet.
    crate::legacy_claim::clear_started_for_test(install.layout.device_dir());
    let claim = install.claim();
    INJECT_AT.with(|at| at.set(Some(Inject::DeviceRows)));
    let resumed = claim.start(&a);
    assert!(
        matches!(resumed, Start::Finished(Outcome::Transient(_))),
        "not a transient finish: {resumed:?}"
    );
    assert!(
        !crate::legacy_claim::claim_started_this_session(install.layout.device_dir()),
        "a transient finish after the move must not fill the set"
    );
}

/// N11: transient details are the page's words, never the OS-user paths inside the underlying
/// store/file errors. The raw error assertions are the positive control that the detector has a
/// path to hide where one exists.
#[test]
fn transient_details_never_carry_os_paths() {
    let path = std::path::PathBuf::from("<home>/private/device.db");
    let raw = path.to_string_lossy().to_string();
    for error in [
        crate::rooms::DeviceStoreError::Lost(path.clone()),
        crate::rooms::DeviceStoreError::Unreadable {
            path: path.clone(),
            reason: "not sqlite".into(),
        },
        crate::rooms::DeviceStoreError::Newer {
            path: path.clone(),
            version: 99,
        },
    ] {
        assert!(
            error.to_string().contains(&raw),
            "positive control: the raw error has no path"
        );
        let transient = store_transient(error, false);
        assert!(!transient.detail.contains(&raw), "{}", transient.detail);
        assert!(transient.detail.contains("device store"));
    }

    let io = std::io::Error::other(format!("cannot open {raw}"));
    assert!(
        io.to_string().contains(&raw),
        "positive control: the raw I/O error has no path"
    );
    let failure = io_failure(io);
    let Failure::Transient(transient) = failure else {
        panic!("not transient")
    };
    assert!(!transient.detail.contains(&raw), "{}", transient.detail);

    let io = std::io::Error::other(format!("cannot open {raw}"));
    let step = db_failure(MovedNotOpenedReason::Open, crate::db::DbError::Io(io));
    let StepFailure::Passing(_, detail) = step else {
        panic!("not passing")
    };
    assert!(!detail.contains(&raw), "{detail}");

    let raw_error = crate::db::DbError::NotPlainSqlite(path.clone());
    assert!(
        raw_error.to_string().contains(&raw),
        "positive control: the raw database error has no path"
    );
    let step = db_failure(MovedNotOpenedReason::Open, raw_error);
    let StepFailure::Moved(_, detail) = step else {
        panic!("not moved-not-opened")
    };
    assert!(!detail.contains(&raw), "{detail}");
}

#[tokio::test]
async fn a_moved_expired_claim_is_held_before_the_worker_can_send() {
    let install = Install::new();
    let db = solo(&install, None, None);
    db.conn.execute(
        "UPDATE form_drafts SET status = 'Queued', data_json = json_patch(data_json, ?1) WHERE form_code = '0619E'",
        [serde_json::json!({
            "submission_claim_token":"moved-expired-claim",
            "submission_claimed_at":"2026-01-01T00:00:00Z",
            "submission_claim_lease_until":"2026-01-01T00:01:00Z"
        }).to_string()],
    ).unwrap();
    drop(db);
    let who = account("moved-send-hold");
    let room = match claim_unlocked(&install, &who) {
        Outcome::Done { room, .. } => room,
        other => panic!("not done: {other:?}"),
    };
    let moved = crate::db::Database::open(install.room_file(&room)).unwrap();
    let handle = std::sync::Arc::new(std::sync::Mutex::new(moved));
    crate::background_cron::run_queue_tick(handle.clone()).await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    drop(handle);

    let conn = rusqlite::Connection::open(install.room_file(&room)).unwrap();
    let (status, raw): (String, String) = conn
        .query_row(
            "SELECT status, data_json FROM form_drafts WHERE form_code = '0619E'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(status, "Queued");
    assert_eq!(data["restored_send_hold"], true);
    assert_eq!(data["submission_claim_token"], "moved-expired-claim");
}

/// #1072 renames the proven original into the claiming room's own folder once the move is
/// proven. A move killed in the copy or rename window and resumed must end exactly like an
/// uninterrupted move: the original preserved inside the claiming room's folder, nothing
/// device-wide, and exactly one copy of the data in the room.
#[test]
fn a_killed_and_resumed_move_preserves_the_original_inside_the_room() {
    let reference = {
        let install = Install::new();
        close(unlocked(&install));
        let room = done_room(&claim_unlocked(&install, &account("a")));
        counts(&install.room_file(&room))
    };
    for point in [
        Cut::AfterRoomDir,
        Cut::AfterLink,
        Cut::AfterUnlink,
        Cut::AfterSafetyFiles,
    ] {
        let install = Install::new();
        close(unlocked(&install));
        let who = account("a");
        claim_cut_at(&install, &who, point);
        let claim = install.claim();
        let room = match claim.start(&who) {
            Start::Ready(ready) => done_room(&ready.claim(&claim)),
            Start::Finished(outcome) => done_room(&outcome),
            other => panic!("{point:?}: {other:?}"),
        };
        assert_eq!(
            counts(&install.room_file(&room)),
            reference,
            "{point:?}: exactly one copy of the data in the room"
        );
        assert!(
            !install.legacy().exists(),
            "{point:?}: the legacy path is empty"
        );
        assert_eq!(
            device_wide_migrated_aside_names(&install),
            Vec::<String>::new(),
            "{point:?}: no device-wide plaintext copy"
        );
        let asides = migrated_aside_paths(&install);
        assert_eq!(asides.len(), 1, "{point:?}: one preserved original");
        assert!(
            asides[0].starts_with(install.layout.room_dir(&room)),
            "{point:?}: the preserved original is inside the claiming room"
        );
    }
}
