//! The owner PIN's host verbs (accounts-and-lock PLAN §B.1, §B.2; pull request B1).
//!
//! `owner_lock_state`, `set_owner_pin`, `verify_owner_pin`, `verify_owner_totp` and `lock_now`, over the store
//! in `bir_core::owner_lock` for the room open on this engine.
//!
//! - The PIN hash runs on one worker thread of its own (`owner-pin`), as `mac_login`'s prompt does, so the engine
//!   never waits on it: the two verbs that hash are async. The worker takes one job at a time from a queue, so
//!   calls sent together are checked one after another (I1) and only one 19 MiB hash is in memory at once.
//! - Hash, commit, answer (L5): the result of the hash is committed (failures + 1 or the reset) before the page is
//!   answered (`bir_core::owner_lock::guarded`).
//! - `lock_now` records the lock first (this process forgets the room's unlock), and the host enforces it in
//!   `ensure_unlocked`. A room with no credential of any kind has no lock: `lock_now` does nothing there (N5).
//!   A lock that comes in while a set or a check is hashing wins over it (N7).
//! - A lost `device.db` (I2) reads as `store_lost`, never as "no PIN": the room is not unlocked, and no PIN may be
//!   set until the emailed reset (B3).
//! - Typed PINs are wiped from memory once used (`Zeroizing`), and Argon2's working memory too (N5).
//! - These verbs read `device.db` only. They check the account gate as every verb does today; B2 moves them to its
//!   `ensure_signed_in`, so they answer while the room is locked.

use std::sync::{Arc, Mutex};

use crate::hooks::{BiometricKind, OwnerProofResult};
use bir_core::owner_lock::{self, AttemptKey, OwnerPinError};
use bir_core::pin::Zeroizing;
use bir_core::rooms::RoomId;
use gpui_shell::host_modules::HostFuture;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};

/// A TOTP proof of the filing file's owner, bound to the session epoch and lock count by the same one-writer rule when Set PIN adopts ownership.
static TOTP_PROVEN: Mutex<Option<(String, u64, u64)>> = Mutex::new(None);

/// A fresh proof that may authorize the first owner PIN after a locked legacy move, bound like the TOTP proof.
static FIRST_PIN_PROVEN: Mutex<Option<(String, u64, u64)>> = Mutex::new(None);

/// A completed email-code sign-in permits exactly one locked Set PIN for the same account.
/// It is not a room unlock, and a device-owner prompt never creates one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AccountSignInProofSource {
    EmailSignIn,
    PinReset,
}

struct AccountSignInProof {
    origin: String,
    user_id: String,
    epoch: u64,
    locks: u64,
    at: std::time::Instant,
    source: AccountSignInProofSource,
}

static ACCOUNT_SIGN_IN_PROOF: Mutex<Option<AccountSignInProof>> = Mutex::new(None);

fn record_email_sign_in_proof(source: AccountSignInProofSource) {
    let snapshot = crate::session::snapshot();
    let Some(owner) = snapshot.owner else {
        tracing::warn!(
            "email sign-in completed without an owner session: no owner-PIN reset proof recorded"
        );
        return;
    };
    *ACCOUNT_SIGN_IN_PROOF
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(AccountSignInProof {
        origin: owner.origin,
        user_id: owner.user_id,
        epoch: snapshot.epoch,
        locks: crate::account_gate::room_lock_generation(),
        at: std::time::Instant::now(),
        source,
    });
}

pub(crate) fn record_email_sign_in_for_reset() {
    record_email_sign_in_proof(AccountSignInProofSource::EmailSignIn);
}

pub(crate) fn record_pin_reset_proof() {
    record_email_sign_in_proof(AccountSignInProofSource::PinReset);
}

fn email_sign_in_proof_state(
    room: &RoomId,
    proof: &Option<AccountSignInProof>,
) -> (bool, bool, bool) {
    const RESET_PROOF_LIFE: std::time::Duration = std::time::Duration::from_secs(10 * 60);
    let snapshot = crate::session::snapshot();
    let same_room = snapshot
        .room
        .as_ref()
        .and_then(|room_snap| room_snap.2.clone())
        .as_ref()
        == Some(room);
    let matches = same_room
        && proof.as_ref().is_some_and(|proof| {
            snapshot.owner.as_ref().is_some_and(|owner| {
                owner.origin == proof.origin
                    && owner.user_id == proof.user_id
                    && proof.epoch == snapshot.epoch
                    && proof.locks == crate::account_gate::room_lock_generation()
                    && proof.at.elapsed() < RESET_PROOF_LIFE
            })
        });
    (same_room, proof.is_some(), matches)
}

fn email_sign_in_proof_matches(room: &RoomId) -> bool {
    let proof = ACCOUNT_SIGN_IN_PROOF
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    email_sign_in_proof_state(room, &proof).2
}

fn pin_reset_proof_matches(room: &RoomId) -> bool {
    let proof = ACCOUNT_SIGN_IN_PROOF
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    email_sign_in_proof_state(room, &proof).2
        && proof
            .as_ref()
            .is_some_and(|proof| proof.source == AccountSignInProofSource::PinReset)
}

fn take_email_sign_in_proof_for_reset(room: &RoomId) -> bool {
    let mut proof = ACCOUNT_SIGN_IN_PROOF
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (same_room, proof_present, matches) = email_sign_in_proof_state(room, &proof);
    if matches {
        *proof = None;
    } else {
        tracing::warn!(
            same_room,
            proof_present,
            "owner-PIN reset refused: no matching account sign-in proof"
        );
    }
    matches
}

fn totp_proven(room: &RoomId) -> bool {
    let snapshot = crate::session::snapshot();
    TOTP_PROVEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|(proven_room, epoch, locks)| {
            proven_room == room.as_str()
                && *epoch == snapshot.epoch
                && *locks == crate::account_gate::room_lock_generation()
        })
}

fn prove_totp(room: &RoomId) {
    let snapshot = crate::session::snapshot();
    *TOTP_PROVEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((
        room.as_str().to_owned(),
        snapshot.epoch,
        crate::account_gate::room_lock_generation(),
    ));
}

fn first_pin_proof_required_in_store(
    store: &bir_core::rooms::DeviceStoreRef,
    room: &RoomId,
) -> bool {
    let owner_pin_exists = owner_lock::owner_lock(store, room)
        .map(|lock| lock.is_some_and(|lock| lock.pin_phc.is_some()))
        .unwrap_or(false);
    !owner_pin_exists && bir_core::legacy_claim::first_owner_pin_proof_required(store, room)
}

pub(crate) fn first_pin_proof_required(room: &RoomId) -> bool {
    first_pin_proof_required_in_store(&bir_core::rooms::device_store_here(), room)
}

/// Record the first-PIN proof only when no client sign-in can be open beside it. The room database write
/// lock serializes this with a client sign-in: a client is ended and the room locked before the proof exists.
pub(crate) fn prove_first_pin_outside_client_session(room: &RoomId) -> Result<(), HostError> {
    crate::bir_module::with_account_database(|db| {
        if crate::client_session::client_session_active(db) {
            crate::account_gate::lock_room_unlocked();
            crate::client_session::clear_taxpayer_sign_in(db)?;
        }
        prove_first_pin(room);
        Ok(())
    })
}

fn first_pin_process_proven(room: &RoomId) -> bool {
    let snapshot = crate::session::snapshot();
    FIRST_PIN_PROVEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|(proven_room, epoch, locks)| {
            proven_room == room.as_str()
                && *epoch == snapshot.epoch
                && *locks == crate::account_gate::room_lock_generation()
        })
}

pub(crate) fn prove_first_pin(room: &RoomId) {
    let snapshot = crate::session::snapshot();
    *FIRST_PIN_PROVEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((
        room.as_str().to_owned(),
        snapshot.epoch,
        crate::account_gate::room_lock_generation(),
    ));
}

fn clear_first_pin_proof(room: &RoomId) {
    let mut proof = FIRST_PIN_PROVEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if proof
        .as_ref()
        .is_some_and(|(proven_room, _, _)| proven_room == room.as_str())
    {
        *proof = None;
    }
}

fn first_pin_proof_matches(room: &RoomId) -> bool {
    first_pin_process_proven(room) || email_sign_in_proof_matches(room)
}

fn take_first_pin_proof(room: &RoomId) -> bool {
    if first_pin_process_proven(room) {
        clear_first_pin_proof(room);
        return true;
    }
    take_email_sign_in_proof_for_reset(room)
}

pub(crate) fn first_pin_proof_required_for_open_room() -> Option<RoomId> {
    let room = open_room().ok()?;
    first_pin_proof_required(&room).then_some(room)
}

/// Whether this process holds a reset proof that Set PIN has not consumed yet.
pub(crate) fn owner_pin_reset_proof_waiting_for_open_room() -> bool {
    let Ok(room) = open_room() else {
        return false;
    };
    pin_reset_proof_matches(&room)
}

pub(crate) fn is_unlocked(_room: &RoomId) -> bool {
    crate::account_gate::room_unlocked()
}

/// Packages B and C's narrow seam to the owner check: true only when the open room has an owner
/// PIN and this process unlocked it. `lock_now` and sign-out clear the process unlock, so both make
/// this false. The caller never sees a PIN or hash.
pub fn owner_pin_unlocked_for_settings() -> Result<bool, HostError> {
    let Some(room) = bir_core::db::open_room_id() else {
        return Ok(false);
    };
    let store = bir_core::rooms::device_store_here();
    if owner_lock::store_lost(&store, &room).map_err(host_error)? {
        return Ok(false);
    }
    let has_pin = owner_lock::owner_lock(&store, &room)
        .map_err(host_error)?
        .is_some_and(|lock| lock.pin_phc.is_some());
    Ok(has_pin && is_unlocked(&room))
}

/// Forget this process's owner unlock when a local session finishes. Locking already forgets it
/// through `lock_now`; sign-out must not leave it behind.
pub(crate) fn owner_session_finished() {
    crate::account_gate::lock_room_unlocked();
}

fn host_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

const NO_ROOM: &str = "No account is open on this device yet.";

/// The room open on this engine.
fn open_room() -> Result<RoomId, HostError> {
    bir_core::db::open_room_id().ok_or_else(|| HostError::new(NO_ROOM))
}

/// The registration for the session's own practice room when its first owner PIN makes the looked-up room a
/// used one. Lookup writes no row for practice accounts, and a missing non-practice row is loss/recovery evidence,
/// never something this verb recreates.
fn practice_room_registration_for_first_pin(room: &RoomId) -> Option<bir_core::rooms::RoomRecord> {
    let owner = crate::session::snapshot().owner?;
    if !owner.practice || *room != bir_core::rooms::room_id_for(&owner.origin, &owner.user_id) {
        return None;
    }
    let email = crate::cloud_account::load_stored()
        .ok()
        .flatten()
        .filter(|stored| stored.user_id == owner.user_id)
        .and_then(|stored| stored.email);
    Some(bir_core::rooms::RoomRecord {
        room_id: room.clone(),
        origin: owner.origin,
        user_id: owner.user_id,
        email,
        created_at: chrono::Utc::now().to_rfc3339(),
        from_legacy: false,
        practice: true,
    })
}

/// The typed PIN, wiped from memory when dropped (N5).
fn pin_text(arguments: &HostArguments) -> Result<Zeroizing<String>, HostError> {
    let typed = arguments.string(0)?;
    if owner_lock::is_pin(typed) {
        Ok(Zeroizing::new(typed.to_owned()))
    } else {
        Err(HostError::new("A PIN is 4 digits."))
    }
}

/// What the lock page reads: whether a room is open, whether its lock store was lost, whether it has an owner PIN
/// (and since when), whether this process unlocked it, and the owner's count and wait.
fn owner_lock_state() -> HostResult {
    crate::account_gate::ensure_signed_in()?;
    let Some(room) = bir_core::db::open_room_id() else {
        return Ok(HostObject::new()
            .field("room_open", false)
            .field("store_lost", false)
            .field("has_pin", false)
            .field("has_credential", false)
            .field("needs_totp", false)
            .field("totp_proven", false)
            .field("reset_proven", false)
            .field("reset_waiting", false)
            .field("first_pin_proof_required", false)
            .field("first_pin_proof_proven", false)
            .field("recovery_key", false)
            .field("device_proof", false)
            .field("biometrics_on", false)
            .field("set_at", HostValue::Null)
            .field("unlocked", false)
            .field("failures", 0.0)
            .field("wait_secs", 0.0)
            .into());
    };
    let store = bir_core::rooms::device_store_here();
    let lost = owner_lock::store_lost(&store, &room).map_err(host_error)?;
    let lock = if lost {
        None
    } else {
        owner_lock::owner_lock(&store, &room).map_err(host_error)?
    };
    let (legacy_pin, legacy_totp, corrupt_legacy_admin) =
        crate::bir_module::filing_admin_lock_kinds_for_display()?;
    let has_pin = lock.as_ref().is_some_and(|lock| lock.pin_phc.is_some()) || legacy_pin.is_some();
    let has_credential = has_pin
        || legacy_totp
        || corrupt_legacy_admin
        || lock.as_ref().is_some_and(|lock| lock.biometrics_on);
    let needs_totp = !has_pin && legacy_totp;
    let proven_totp = needs_totp && totp_proven(&room);
    let first_required =
        lock.as_ref().is_none_or(|lock| lock.pin_phc.is_none()) && first_pin_proof_required(&room);
    let first_proven = first_required && first_pin_proof_matches(&room);
    let recovery_key = crate::bir_module::filing_admin_recovery_key_configured().unwrap_or(false);
    let device_proof = first_required
        && bir_core::legacy_claim::first_owner_pin_device_proof_offered(&store, &room);
    let attempts = store
        .with(false, |store| store.attempts(&AttemptKey::owner(&room)))
        .map_err(host_error)?
        .unwrap_or_default();
    let wait = attempts.wait_left_secs(&bir_core::boot_clock::read());
    Ok(HostObject::new()
        .field("room_open", true)
        .field("store_lost", lost)
        .field("has_pin", has_pin)
        .field("has_credential", has_credential)
        .field("needs_totp", needs_totp)
        .field("totp_proven", proven_totp)
        .field("reset_proven", email_sign_in_proof_matches(&room))
        .field("reset_waiting", pin_reset_proof_matches(&room))
        .field("first_pin_proof_required", first_required)
        .field("first_pin_proof_proven", first_proven)
        .field("recovery_key", recovery_key)
        .field("device_proof", device_proof)
        .field(
            "biometrics_on",
            lock.as_ref().is_some_and(|lock| lock.biometrics_on),
        )
        .field(
            "set_at",
            lock.and_then(|lock| lock.set_at)
                .map_or(HostValue::Null, HostValue::from),
        )
        .field(
            "unlocked",
            !lost
                && if first_required {
                    is_unlocked(&room)
                } else {
                    !has_credential || is_unlocked(&room)
                },
        )
        .field("failures", attempts.failures as f64)
        .field("wait_secs", wait as f64)
        .into())
}

#[cfg(test)]
pub(crate) mod hold {
    //! Tests only: hold the hash thread before it hashes, and record the thread each hash ran on.
    use std::sync::{Condvar, Mutex};

    pub static HELD: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
    pub static HASHED_ON: Mutex<Vec<std::thread::ThreadId>> = Mutex::new(Vec::new());

    pub fn before_the_hash() {
        let (held, released) = &HELD;
        let mut held = held.lock().unwrap();
        while *held {
            held = released.wait(held).unwrap();
        }
        HASHED_ON.lock().unwrap().push(std::thread::current().id());
    }
}

type Job = Box<dyn FnOnce() + Send>;

/// The one `owner-pin` worker's queue, started on first use. A job that panics is caught, so the worker lives on;
/// a worker that could not start leaves a queue nobody reads, and every call answers an error.
fn worker() -> std::sync::mpsc::Sender<Job> {
    static QUEUE: std::sync::OnceLock<Mutex<std::sync::mpsc::Sender<Job>>> =
        std::sync::OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (queue, jobs) = std::sync::mpsc::channel::<Job>();
            let started = std::thread::Builder::new()
                .name("owner-pin".into())
                .spawn(move || {
                    for job in jobs {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                });
            if let Err(error) = started {
                tracing::error!("the owner PIN worker did not start: {error}");
            }
            Mutex::new(queue)
        })
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Queue `work` on the `owner-pin` worker and answer its result to the page when it ends.
pub(crate) fn off_the_engine(
    work: impl FnOnce() -> HostResult + Send + 'static,
) -> Result<HostFuture, HostError> {
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    worker()
        .send(Box::new(move || {
            #[cfg(test)]
            hold::before_the_hash();
            let _ = sender.send(work());
        }))
        .map_err(|_| HostError::new("the PIN check could not start"))?;
    Ok(Box::pin(async move {
        receiver
            .await
            .unwrap_or_else(|_| Err(HostError::new("the PIN check ended without an answer")))
    }))
}

/// Run `work` on a new thread and answer its result to the page when it ends. Biometric prompts use this rather
/// than the one PIN worker: a sheet that stalls or never returns can never queue in front of PIN verify/set.
fn off_the_engine_on_own_thread(
    thread_name: &'static str,
    work: impl FnOnce() -> HostResult + Send + 'static,
) -> Result<HostFuture, HostError> {
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    std::thread::Builder::new()
        .name(thread_name.into())
        .spawn(move || {
            #[cfg(test)]
            hold::before_the_hash();
            let _ = sender.send(work());
        })
        .map_err(|error| {
            tracing::error!(error = %error, "the device proof did not start");
            HostError::new("the device proof could not start")
        })?;
    Ok(Box::pin(async move {
        receiver
            .await
            .unwrap_or_else(|_| Err(HostError::new("the device proof ended without an answer")))
    }))
}

/// Set the owner PIN of the open room: a room with no PIN yet, or one this process unlocked with its PIN; never
/// while its lock store is lost (I2). The room counts as unlocked afterwards (the owner just chose it). A lock that
/// came in after the set was asked for wins: no PIN is stored, and the answer says the device was locked (N7, F2).
fn set_owner_pin(arguments: &HostArguments) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let typed = pin_text(arguments)?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    if owner_lock::store_lost(&store, &room).map_err(host_error)? {
        return Err(host_error(OwnerPinError::StoreLost));
    }
    let owner_pin = owner_lock::owner_lock(&store, &room)
        .map_err(host_error)?
        .and_then(|lock| lock.pin_phc);
    let (legacy_pin, legacy_totp) = if owner_pin.is_none() {
        crate::bir_module::filing_admin_lock_kinds()?
    } else {
        (None, false)
    };
    let has_credential = owner_pin.is_some() || legacy_pin.is_some() || legacy_totp;
    let adopting_after_totp =
        owner_pin.is_none() && legacy_pin.is_none() && legacy_totp && totp_proven(&room);
    let resetting_after_email_sign_in = has_credential
        && !is_unlocked(&room)
        && !adopting_after_totp
        && take_email_sign_in_proof_for_reset(&room);
    if has_credential
        && !is_unlocked(&room)
        && !adopting_after_totp
        && !resetting_after_email_sign_in
    {
        return Err(HostError::new("Unlock with your current PIN first."));
    }
    let first_pin_required = owner_pin.is_none() && first_pin_proof_required(&room);
    let first_pin_unlocked_at_start = is_unlocked(&room);
    let first_pin_process_proof = first_pin_required && first_pin_process_proven(&room);
    let first_pin_email_proof = first_pin_required
        && !first_pin_unlocked_at_start
        && !first_pin_process_proof
        && email_sign_in_proof_matches(&room);
    if first_pin_required
        && !first_pin_unlocked_at_start
        && !first_pin_process_proof
        && !first_pin_email_proof
    {
        return Err(host_error(OwnerPinError::ProofRequired));
    }
    let replacing_existing_pin = owner_pin.is_some() || legacy_pin.is_some();
    let first_owner_pin = owner_pin.is_none();
    let locks_then = crate::account_gate::room_lock_generation();
    off_the_engine(move || {
        let registration = first_owner_pin
            .then(|| practice_room_registration_for_first_pin(&room))
            .flatten();
        // F2: the lock counter is read again once the hash is made, and held across the write and the unlock, so a
        // lock_now that came after this set was queued means no PIN is stored.
        owner_lock::set_owner_pin_with_room_registration(
            &store,
            &room,
            &typed,
            registration.as_ref(),
            |write| {
                if crate::account_gate::room_lock_generation() != locks_then {
                    return Err(OwnerPinError::LockedMeanwhile);
                }
                // The proof's check, consumption, generation check and write are one serialized path here:
                // a lock or a second queued set cannot reuse it. File access itself is outside the owner lock's
                // threat model: someone who can write this login's device store can already read the room database.
                if first_pin_required
                    && !first_pin_unlocked_at_start
                    && !take_first_pin_proof(&room)
                {
                    return Err(OwnerPinError::ProofRequired);
                }
                write()?;
                crate::bir_module::retire_legacy_admin_pin().map_err(|error| {
                    OwnerPinError::Store(bir_core::rooms::DeviceStoreError::Io(
                        std::io::Error::other(error.to_string()),
                    ))
                })?;
                if replacing_existing_pin {
                    crate::account_gate::lock_room_unlocked();
                } else {
                    crate::account_gate::unlock_room(
                        locks_then,
                        crate::account_gate::UnlockSubject::Owner,
                    )
                    .map_err(|error| {
                        OwnerPinError::Store(bir_core::rooms::DeviceStoreError::Io(
                            std::io::Error::other(error.to_string()),
                        ))
                    })?;
                }
                Ok(())
            },
        )
        .map_err(host_error)?;
        Ok(HostValue::Null)
    })
}

/// Check the owner PIN of the open room under the persisted limit. True on a match (the room counts as unlocked
/// from then on, whatever thread the check ended on, unless a lock came in while it hashed), false on a miss; a
/// wait running, or started by this miss, is an error that says how long.
fn verify_owner_pin(arguments: &HostArguments) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let typed = pin_text(arguments)?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    let owner_pin = owner_lock::owner_lock(&store, &room)
        .map_err(host_error)?
        .and_then(|lock| lock.pin_phc);
    let legacy_pin = if owner_pin.is_none() {
        crate::bir_module::filing_admin_pin_hash()?
    } else {
        None
    };
    let first_pin_required = owner_pin.is_none() && first_pin_proof_required(&room);
    let first_pin_unlocked_at_start = is_unlocked(&room);
    if first_pin_required
        && legacy_pin.is_some()
        && !first_pin_unlocked_at_start
        && !first_pin_proof_matches(&room)
    {
        return Err(host_error(OwnerPinError::ProofRequired));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    off_the_engine(move || {
        let now = bir_core::boot_clock::read();
        let attempt = if owner_pin.is_some() {
            owner_lock::verify_owner_pin(&store, &room, &typed, &now).map_err(host_error)?
        } else if let Some(stored) = legacy_pin.clone() {
            let mut legacy_match = false;
            let guarded = owner_lock::guarded(&store, &AttemptKey::owner(&room), &now, || {
                legacy_match = bir_core::pin::check(&stored, &typed)
                    .map(|check| check.matched())
                    .map_err(OwnerPinError::from)?;
                Ok::<bool, OwnerPinError>(legacy_match)
            });
            let attempt = match guarded {
                Ok(attempt) => attempt,
                Err(owner_lock::GuardError::Store(error)) => {
                    return Err(host_error(OwnerPinError::Store(error)));
                }
                Err(owner_lock::GuardError::Check(error)) => return Err(host_error(error)),
            };
            let adopted = if attempt == owner_lock::Attempt::Matched && legacy_match {
                if first_pin_required
                    && !first_pin_unlocked_at_start
                    && !take_first_pin_proof(&room)
                {
                    return Err(host_error(OwnerPinError::ProofRequired));
                }
                let adopted = owner_lock::adopt_legacy_pin(&store, &room, &typed, &stored)
                    .map_err(host_error)?;
                if adopted {
                    crate::bir_module::retire_legacy_admin_pin().map_err(|error| {
                        host_error(OwnerPinError::Store(bir_core::rooms::DeviceStoreError::Io(
                            std::io::Error::other(error.to_string()),
                        )))
                    })?;
                }
                adopted
            } else {
                false
            };
            if attempt == owner_lock::Attempt::Matched && legacy_match && !adopted {
                return Ok(HostValue::Bool(false));
            }
            attempt
        } else {
            owner_lock::verify_owner_pin(&store, &room, &typed, &now).map_err(host_error)?
        };
        let matched = crate::auth_limiter::answer(attempt)?;
        let unlocked = matched
            && crate::account_gate::unlock_room(
                locks_then,
                crate::account_gate::UnlockSubject::Owner,
            )
            .map_err(host_error)?;
        Ok(HostValue::Bool(unlocked))
    })
}

/// Check the filing file's authenticator for a TOTP-only room. A match proves ownership for the immediate
/// Set PIN adoption, but deliberately does not unlock before the owner PIN exists.
fn verify_owner_totp(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_signed_in()?;
    let token = arguments.string(0)?;
    let room = open_room()?;
    let matched =
        crate::auth_limiter::guarded_admin(|| crate::bir_module::filing_admin_totp_matches(token))?;
    if matched {
        prove_totp(&room);
    }
    Ok(HostValue::Bool(matched))
}

/// Lock the open room now: true when it has a lock (its owner PIN, or a lost store, which never reads as
/// unlocked) and this process forgot its unlock; false, and nothing done, in a room with no lock (N5) or with no
/// room open. B2 makes the host enforce it.
fn lock_now() -> HostResult {
    if !crate::account_gate::is_unlocked()
        || !crate::bir_module::room_is_open()
        || crate::bir_module::open_room_has_no_lock_configured()?
    {
        return Ok(HostValue::Bool(false));
    }
    crate::account_gate::lock_room_unlocked();
    Ok(HostValue::Bool(true))
}

fn biometric_kind_name(kind: BiometricKind) -> &'static str {
    match kind {
        BiometricKind::FaceId => "face_id",
        BiometricKind::TouchId => "touch_id",
        BiometricKind::WindowsHello => "windows_hello",
        BiometricKind::None => "none",
    }
}

fn proof_name(result: OwnerProofResult) -> &'static str {
    match result {
        OwnerProofResult::Verified => "verified",
        OwnerProofResult::Cancelled => "cancelled",
        OwnerProofResult::LockedOut => "locked_out",
        OwnerProofResult::Unavailable => "unavailable",
    }
}

fn effective_biometrics_enabled(
    lock: Option<&owner_lock::OwnerLock>,
    check: &crate::hooks::BiometricCheck,
) -> bool {
    let apple_without_state = matches!(check.kind, BiometricKind::FaceId | BiometricKind::TouchId)
        && check.apple_domain_state.is_none();
    !apple_without_state
        && lock.is_some_and(|lock| {
            owner_lock::biometrics_state_matches(lock, check.apple_domain_state.as_deref())
        })
}

/// The small part of the OS the biometric verbs use. Tests double it; production delegates to the installed hooks.
trait BiometricOs: Send + Sync {
    fn check(&self) -> crate::hooks::BiometricCheck;
    fn prove_biometric(&self, reason: &str) -> OwnerProofResult;
    fn prove_device_owner(&self, reason: &str) -> OwnerProofResult;
}

struct HookBiometricOs;

impl BiometricOs for HookBiometricOs {
    fn check(&self) -> crate::hooks::BiometricCheck {
        crate::hooks::hooks().biometric_check()
    }

    fn prove_biometric(&self, reason: &str) -> OwnerProofResult {
        crate::hooks::hooks().prove_biometric(reason, "")
    }

    fn prove_device_owner(&self, reason: &str) -> OwnerProofResult {
        crate::hooks::hooks().prove_device_owner(reason, "")
    }
}

#[cfg(not(test))]
const OS_PROMPT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
#[cfg(test)]
const OS_PROMPT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Run one OS prompt on its own thread and stop waiting for it after a bound. A prompt that never answers is
/// abandoned rather than allowed to hold the PIN worker or this verb open forever; the worker thread itself is
/// detached because the platform APIs expose no common cancel handle.
fn proof_with_timeout(
    work: impl FnOnce() -> OwnerProofResult + Send + 'static,
) -> OwnerProofResult {
    let (sender, receiver) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new()
        .name("owner-biometric-os-prompt".into())
        .spawn(move || {
            let _ = sender.send(work());
        });
    if started.is_err() {
        return OwnerProofResult::Unavailable;
    }
    receiver
        .recv_timeout(OS_PROMPT_TIMEOUT)
        .unwrap_or(OwnerProofResult::Unavailable)
}

/// Whether the stored switch is still effective. A changed or missing Apple enrolment state turns the persisted
/// switch off at once, so a later enrolment change cannot keep widening who may unlock.
fn effective_biometrics_and_disable_stale(
    store: &bir_core::rooms::DeviceStoreRef,
    room: &RoomId,
    lock: Option<&owner_lock::OwnerLock>,
    check: &crate::hooks::BiometricCheck,
) -> Result<bool, OwnerPinError> {
    let enabled = effective_biometrics_enabled(lock, check);
    if lock.is_some_and(|lock| lock.biometrics_on) && !enabled {
        owner_lock::set_owner_biometrics(store, room, false, None)?;
    }
    Ok(enabled)
}

/// Whether this is still the same signed-in account/room the prompt was started for.
fn same_signed_in_room(room: &RoomId) -> bool {
    crate::account_gate::ensure_signed_in().is_ok()
        && bir_core::db::open_room_id().as_ref() == Some(room)
}

fn biometric_state_object(check: &crate::hooks::BiometricCheck, enabled: bool) -> HostValue {
    HostObject::new()
        .field("kind", biometric_kind_name(check.kind))
        .field("enabled", enabled)
        .into()
}

/// The biometric offer for the open room. Blocking OS availability runs on its own thread; the answer never
/// includes the account, TIN or enrolled-state bytes.
fn owner_biometric_state_with(os: Arc<dyn BiometricOs>) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    off_the_engine_on_own_thread("owner-biometric-state", move || {
        let check = os.check();
        let lock = owner_lock::owner_lock(&store, &room).map_err(host_error)?;
        let enabled = effective_biometrics_and_disable_stale(&store, &room, lock.as_ref(), &check)
            .map_err(host_error)?;
        Ok(biometric_state_object(&check, enabled))
    })
}

fn owner_biometric_state() -> Result<HostFuture, HostError> {
    owner_biometric_state_with(Arc::new(HookBiometricOs))
}

/// Turn biometric unlock on or off for the open room. Turning it on first proves the device owner with that same
/// biometry; the PIN stays the fallback and no PIN is ever read or written here.
fn set_owner_biometrics_with(
    arguments: &HostArguments,
    os: Arc<dyn BiometricOs>,
) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let enabled = arguments.boolean(0)?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    let locks_then = crate::account_gate::room_lock_generation();
    off_the_engine_on_own_thread("owner-biometric-set", move || {
        if !owner_lock::owner_lock(&store, &room)
            .map_err(host_error)?
            .is_some_and(|lock| lock.pin_phc.is_some())
        {
            return Err(host_error(OwnerPinError::NoPin));
        }
        if !is_unlocked(&room) {
            return Err(HostError::new("Unlock with your PIN first."));
        }
        let check = os.check();
        if enabled {
            if matches!(check.kind, BiometricKind::None) {
                return Err(HostError::new(
                    "Biometric unlock is not set up on this device.",
                ));
            }
            let proof = proof_with_timeout(move || {
                os.prove_biometric("Turn on biometric unlock for Buwiz Forms")
            });
            if proof != OwnerProofResult::Verified {
                return Ok(HostObject::new()
                    .field("kind", biometric_kind_name(check.kind))
                    .field("enabled", false)
                    .field("proof", proof_name(proof))
                    .into());
            }
            // The prompt can outlive the page state that started it. Before writing the switch, prove this is
            // still the same signed-in room, still PIN-unlocked, and no newer lock won meanwhile.
            if !same_signed_in_room(&room)
                || !is_unlocked(&room)
                || crate::account_gate::room_lock_generation() != locks_then
            {
                return Ok(HostObject::new()
                    .field("kind", biometric_kind_name(check.kind))
                    .field("enabled", false)
                    .field("proof", "cancelled")
                    .into());
            }
        }
        owner_lock::set_owner_biometrics(
            &store,
            &room,
            enabled,
            check.apple_domain_state.as_deref(),
        )
        .map_err(host_error)?;
        Ok(HostObject::new()
            .field("kind", biometric_kind_name(check.kind))
            .field("enabled", enabled)
            .field("proof", if enabled { "verified" } else { "not_needed" })
            .into())
    })
}

fn set_owner_biometrics(arguments: &HostArguments) -> Result<HostFuture, HostError> {
    set_owner_biometrics_with(arguments, Arc::new(HookBiometricOs))
}

/// Unlock the open room with the device's enrolled biometry. This releases exactly what a correct owner PIN would
/// release: this process's owner unlock. A cancelled, unavailable or mismatched prompt changes nothing.
fn unlock_owner_biometric_with(os: Arc<dyn BiometricOs>) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    let locks_then = crate::account_gate::room_lock_generation();
    let epoch_then = crate::session::snapshot().epoch;
    off_the_engine_on_own_thread("owner-biometric-unlock", move || {
        let check = os.check();
        let lock = owner_lock::owner_lock(&store, &room).map_err(host_error)?;
        let enabled = lock.as_ref().is_some_and(|lock| lock.pin_phc.is_some())
            && effective_biometrics_and_disable_stale(&store, &room, lock.as_ref(), &check)
                .map_err(host_error)?;
        if matches!(check.kind, BiometricKind::None) || !enabled {
            return Ok(HostObject::new()
                .field("kind", biometric_kind_name(check.kind))
                .field("proof", "unavailable")
                .field("unlocked", false)
                .field("client_ended", false)
                .into());
        }
        let proof = proof_with_timeout(move || os.prove_biometric("Unlock Buwiz Forms"));
        let session_bound = same_signed_in_room(&room)
            && crate::session::snapshot().epoch == epoch_then
            && crate::account_gate::room_lock_generation() == locks_then;
        let client_session = crate::client_session::client_session_active_here();
        let client_ended = proof == OwnerProofResult::Verified && client_session && session_bound;
        if client_ended {
            crate::bir_module::with_account_database(|db| {
                crate::account_gate::lock_room_unlocked();
                crate::client_session::clear_taxpayer_sign_in(db)?;
                Ok(())
            })?;
        }
        // Biometry is enough to end a stale client session, but not enough to open the owner's
        // room out of it: the owner still enters the PIN or recovery key next.
        let unlocked = proof == OwnerProofResult::Verified
            && !client_session
            && session_bound
            && crate::account_gate::unlock_room(
                locks_then,
                crate::account_gate::UnlockSubject::Owner,
            )
            .map_err(host_error)?;
        Ok(HostObject::new()
            .field("kind", biometric_kind_name(check.kind))
            .field("proof", proof_name(proof))
            .field("unlocked", unlocked)
            .field("client_ended", client_ended)
            .into())
    })
}

fn unlock_owner_biometric() -> Result<HostFuture, HostError> {
    unlock_owner_biometric_with(Arc::new(HookBiometricOs))
}

/// Prove the device owner, allowing the device passcode where the OS offers it. This proof does not unlock the room
/// and never resets a PIN by itself.
fn prove_device_owner_with(os: Arc<dyn BiometricOs>) -> Result<HostFuture, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let room = open_room()?;
    let store = bir_core::rooms::device_store_here();
    let locks_then = crate::account_gate::room_lock_generation();
    let epoch_then = crate::session::snapshot().epoch;
    off_the_engine_on_own_thread("owner-device-proof", move || {
        let proof = proof_with_timeout(move || {
            os.prove_device_owner("Confirm it is you to continue as the owner")
        });
        let session_bound = same_signed_in_room(&room)
            && crate::session::snapshot().epoch == epoch_then
            && crate::account_gate::room_lock_generation() == locks_then;
        let first_pin_device_proof = proof == OwnerProofResult::Verified
            && session_bound
            && first_pin_proof_required_in_store(&store, &room)
            && bir_core::legacy_claim::first_owner_pin_device_proof_offered(&store, &room);
        if first_pin_device_proof {
            prove_first_pin_outside_client_session(&room).map_err(host_error)?;
        } else if proof == OwnerProofResult::Verified
            && crate::client_session::client_session_active_here()
            && session_bound
        {
            crate::bir_module::with_account_database(|db| {
                crate::account_gate::lock_room_unlocked();
                crate::client_session::clear_taxpayer_sign_in(db)?;
                Ok(())
            })?;
        }
        Ok(HostObject::new().field("proof", proof_name(proof)).into())
    })
}

fn prove_device_owner() -> Result<HostFuture, HostError> {
    prove_device_owner_with(Arc::new(HookBiometricOs))
}

pub fn register(module: HostModule) -> HostModule {
    module
        .function("owner_lock_state", |_| owner_lock_state())
        .async_function("set_owner_pin", set_owner_pin)
        .async_function("verify_owner_pin", verify_owner_pin)
        .function("verify_owner_totp", verify_owner_totp)
        .function("lock_now", |_| lock_now())
        .async_function("owner_biometric_state", |_| owner_biometric_state())
        .async_function("set_owner_biometrics", set_owner_biometrics)
        .async_function("unlock_owner_biometric", |_| unlock_owner_biometric())
        .async_function("prove_device_owner", |_| prove_device_owner())
}

pub const DECLARATIONS: &str = r#"
export interface OwnerLockState {
    /** An account's room is open on this device. */
    room_open: boolean;
    /** This device's lock store was lost (device.db missing or made again): never unlocked, and no PIN may be set until the emailed reset. */
    store_lost: boolean;
    /** The room has an owner PIN, or the filing-file PIN that becomes it on first match. */
    has_pin: boolean;
    /** Any credential guards the room (a PIN, an authenticator, or biometrics): Set PIN is never a bypass. */
    has_credential: boolean;
    /** No PIN guards the room but the filing file's authenticator does: prove it, then Set PIN adopts ownership. */
    needs_totp: boolean;
    /** The authenticator proof for this sign-in epoch succeeded; Set PIN is required next. */
    totp_proven: boolean;
    /** A fresh email-code sign-in for this same account succeeded in this session; the next Set PIN is the reset. */
    reset_proven: boolean;
    /** A PIN-reset verification from this session is still waiting for its replacement PIN. */
    reset_waiting: boolean;
    /** This room came from a locked older file and its first owner PIN still needs a fresh proof in this process. */
    first_pin_proof_required: boolean;
    /** That fresh proof exists in this process; a relaunch or lock forgets it. */
    first_pin_proof_proven: boolean;
    /** The filing file still carries the administrator recovery key, so it can be offered as a proof. */
    recovery_key: boolean;
    /** The upgrade page's own device-login fallback is still available for this file on this device. */
    device_proof: boolean;
    /** Biometric unlock is switched on and still matches the enrolled biometry state stored with it. */
    biometrics_on: boolean;
    /** When the owner PIN was set (RFC 3339), or null. */
    set_at: string | null;
    /** This app's own check unlocked the room since its last lock, or the room has no credential (nothing to unlock). */
    unlocked: boolean;
    /** Wrong owner PINs in a row. */
    failures: number;
    /** Seconds left of the owner's current wait; 0 when none. */
    wait_secs: number;
}
/** The owner lock of the open room; reads the device store only. */
export function owner_lock_state(): OwnerLockState;
/** Set the owner PIN (exactly 4 digits) of the open room: one with no PIN yet, or one unlocked with its current PIN; refused while the store is lost. Hashed off the engine thread. */
export function set_owner_pin(pin: string): Promise<null>;
/** Check the owner PIN under the persisted limit, hashed off the engine thread. A filing-file PIN not yet adopted is checked first and becomes the owner PIN on its match. */
export function verify_owner_pin(pin: string): Promise<boolean>;
/** Check the filing file's authenticator in a TOTP-only room. A match permits the immediate Set PIN adoption; it does not unlock by itself. */
export function verify_owner_totp(token: string): boolean;
/** Lock the open room now. False, and nothing done, in a room with no owner PIN. */
export function lock_now(): boolean;

export type BiometricKind = "none" | "face_id" | "touch_id" | "windows_hello";
export type OwnerProof = "verified" | "cancelled" | "locked_out" | "unavailable" | "not_needed";

export interface OwnerBiometricState {
    /** The biometric this device can offer, or none. Never an account, taxpayer or TIN. */
    kind: BiometricKind;
    /** The room's switch is on and its stored Apple enrolled-biometry state still matches. */
    enabled: boolean;
}
/** The biometric unlock offer of the open room, checked off the engine thread. */
export function owner_biometric_state(): Promise<OwnerBiometricState>;

export interface OwnerBiometricAnswer extends OwnerBiometricState {
    /** How enabling ended; not_needed when the switch was turned off. */
    proof: OwnerProof;
}
/** Turn biometric unlock on or off for the open, PIN-unlocked room. Turning it on first proves the device owner. */
export function set_owner_biometrics(enabled: boolean): Promise<OwnerBiometricAnswer>;

export interface OwnerBiometricUnlock extends OwnerBiometricState {
    proof: OwnerProof;
    /** True only after the OS verified the enrolled biometry outside a client session; exactly what a correct owner PIN would release. */
    unlocked: boolean;
    /** True when the proof ended a stale client session and left the owner's room locked for the PIN or recovery key. */
    client_ended: boolean;
}
/** Unlock the open room with its enrolled biometry; cancelled or unavailable changes nothing. */
export function unlock_owner_biometric(): Promise<OwnerBiometricUnlock>;

export interface DeviceOwnerProof {
    proof: OwnerProof;
}
/** Prove the device owner, allowing the device passcode where the OS offers it; it never unlocks the room or resets a PIN by itself. */
export function prove_device_owner(): Promise<DeviceOwnerProof>;
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
    use rusqlite::params;

    /// A device folder in a temporary directory with one room open on this thread, and its `rooms` row.
    struct Room {
        _folder: tempfile::TempDir,
        id: RoomId,
        user: String,
        practice: bool,
        _turn: bir_core::db::RoomPathTestTurn,
    }

    impl Room {
        fn open(user: &str) -> Self {
            Self::open_with(user, false, true)
        }

        fn open_practice_without_row(user: &str) -> Self {
            Self::open_with(user, true, false)
        }

        fn open_with(user: &str, practice: bool, room_row: bool) -> Self {
            let turn = crate::open_room::room_test_turn();
            // These verbs sit behind the signed-in account gate as production does. The process-wide test
            // bypass is deliberately not assumed here: parallel suites may hide it with a config override.
            crate::account_gate::set_unlocked(true);
            let folder = tempfile::tempdir().unwrap();
            bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
            bir_core::rooms::forget_ephemeral_device_store();
            // Single-room mode names the device folder; the room is open beside it.
            bir_core::db::set_database_path_override(Some(folder.path().join("bir_data.db")));
            let layout = Layout::at(folder.path());
            let id = room_id_for("https://api.buwiz.com", user);
            // device.db first, as on a new install: with rooms/ on disk and no device.db it would be "lost".
            let store = DeviceStore::open(&layout).unwrap();
            if room_row {
                store
                    .add_room(&RoomRecord {
                        room_id: id.clone(),
                        origin: "https://api.buwiz.com".into(),
                        user_id: user.into(),
                        email: None,
                        created_at: "2026-11-27T00:00:00+00:00".into(),
                        from_legacy: false,
                        practice: false,
                    })
                    .unwrap();
            }
            layout.create_room_dir(&id).unwrap();
            let claimant = bir_core::legacy_claim::Claimant {
                server_url: "https://api.buwiz.com".into(),
                user_id: user.into(),
                email: None,
                practice,
            };
            let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
                .unwrap()
                .start(&claimant);
            crate::session::open_room_in_place_for_test_with_practice(
                &layout,
                id.clone(),
                user.into(),
                "https://api.buwiz.com".into(),
                practice,
            )
            .unwrap();
            Self {
                _folder: folder,
                id,
                user: user.into(),
                practice,
                _turn: turn,
            }
        }

        /// Close every process-wide session/unlock fact and open the same room again, as a relaunch reads it.
        fn reopen(&self) {
            crate::session::close(crate::session::Reason::PageClosed);
            bir_core::db::set_open_room_database(None);
            crate::account_gate::lock_room_unlocked();
            crate::account_gate::set_unlocked(true);
            crate::session::open_room_in_place_for_test_with_practice(
                &Layout::at(self._folder.path()),
                self.id.clone(),
                self.user.clone(),
                "https://api.buwiz.com".into(),
                self.practice,
            )
            .unwrap();
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            crate::session::close(crate::session::Reason::SignOut);
            bir_core::db::set_open_room_database(None);
            bir_core::db::set_database_path_override(None);
            bir_core::platform::set_device_dir_override(None);
            crate::account_gate::lock_room_unlocked();
            *ACCOUNT_SIGN_IN_PROOF
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            *FIRST_PIN_PROVEN
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        }
    }

    fn call(name: &str, values: Vec<HostValue>) -> HostResult {
        let module = register(HostModule::new("bir"));
        let arguments = HostArguments::new(values);
        if name == "owner_lock_state" || name == "lock_now" {
            return module.call(name, &arguments);
        }
        futures::executor::block_on(module.begin(name, &arguments)?)
    }

    fn state() -> serde_json::Value {
        crate::bir_module::to_json(&call("owner_lock_state", vec![]).unwrap())
    }

    fn pin(value: &str) -> Vec<HostValue> {
        vec![HostValue::Str(value.into())]
    }

    /// A scripted account server for the email-code path a forgotten-PIN reset relies on.
    struct ResetEmailHttp;

    impl bir_core::cloud_account::Http for ResetEmailHttp {
        fn exchange(
            &mut self,
            request: &bir_core::cloud_account::HttpRequest,
        ) -> Result<bir_core::cloud_account::HttpResponse, bir_core::cloud_account::CloudError>
        {
            let body = if request.url.ends_with("/auth/email/start") {
                r#"{"request_id":"reset-request","expires_in":300,"resend_after":300,"code_length":6}"#
            } else if request.url.ends_with("/auth/email/verify") {
                r#"{"access_token":"access","refresh_token":"refresh","expires_in":900}"#
            } else if request.url.ends_with("/me") {
                r#"{"user_id":"user-email-proof-reset","email":"owner@example.test"}"#
            } else {
                return Err(bir_core::cloud_account::CloudError::Network(
                    "unexpected account-server path".into(),
                ));
            };
            Ok(bir_core::cloud_account::HttpResponse {
                status: 200,
                body: body.into(),
            })
        }
    }

    /// Start and approve a real email-code sign-in; the approved verify is what records the reset proof.
    fn verify_email_code_for_reset(room: &Room) {
        const SERVER: &str = "https://api.buwiz.com";
        let pending = room._folder.path().join("reset-pending.json");
        let account = room._folder.path().join("reset-account.json");
        bir_core::test_env::with_vars_scoped(
            [
                (
                    bir_core::email_sign_in::ENV_PENDING_FILE,
                    Some(pending.to_str().unwrap()),
                ),
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account.to_str().unwrap()),
                ),
            ],
            || {
                let mut http = ResetEmailHttp;
                crate::cloud_email::start_with(&mut http, SERVER, "owner@example.test", 1_000)
                    .unwrap();
                let answer = crate::cloud_email::verify_with(&mut http, "123456", 1_010).unwrap();
                assert_eq!(
                    crate::bir_module::to_json(&answer)["outcome"],
                    "approved",
                    "the reset proof comes from the real verify path"
                );
            },
        );
    }

    fn add_taxpayer(root: &str) {
        crate::bir_module::with_lock_database(|db| {
            db.create_taxpayer(bir_core::tax_profile::NewTaxpayer {
                tin_root: root.into(),
                name: "Example Trading Corp".into(),
                taxpayer_type: bir_core::profile::TaxpayerType::Corporation,
                birth_date: None,
                head_office: bir_core::tax_profile::BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "1 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000000".into(),
                    email: "office@example.com".into(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
    }

    fn write_missing_solo_admin(root: &str) {
        add_taxpayer(root);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "solo")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting("admin_tin_root", root)
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_pin_hash(root, Some(&bir_core::crypto::hash_pin("0817")))
                .map_err(|error| HostError::new(error.to_string()))?;
            let conn = db.conn_for_tests();
            conn.execute("DELETE FROM profiles", [])
                .map_err(|error| HostError::new(error.to_string()))?;
            conn.execute("DELETE FROM taxpayers", [])
                .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    /// The missing solo administrator row is corrupt lock state: the room stays locked.
    /// With an owner PIN in device.db, the owner proof is still the way back in.
    #[test]
    fn a_missing_solo_row_with_an_owner_pin_stays_locked_and_reads_the_owner_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let _room = Room::open("user-missing-solo-owner-pin");
        call("set_owner_pin", pin("2468")).unwrap();
        write_missing_solo_admin(ROOT);

        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert_eq!(
            crate::account_gate::ensure_unlocked()
                .unwrap_err()
                .message(),
            crate::account_gate::LOCKED_MESSAGE
        );
        let shown = state();
        assert_eq!(shown["store_lost"], false);
        assert_eq!(shown["has_pin"], true);
        assert_eq!(
            call("verify_owner_pin", pin("2468")).unwrap(),
            HostValue::Bool(true),
            "the owner proof in device.db remains the way back in"
        );
        crate::account_gate::ensure_unlocked().unwrap();
    }

    /// With no owner PIN the same corruption is still a lock, never "no lock":
    /// the verdict is false, `lock_now` engages, and the strict auth read fails closed.
    #[test]
    fn a_missing_solo_row_without_an_owner_pin_is_a_lock_not_no_lock() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let _room = Room::open("user-missing-solo-no-owner-pin");
        write_missing_solo_admin(ROOT);

        assert_eq!(
            crate::bir_module::open_room_has_no_lock_configured().unwrap(),
            false,
            "the missing row is corrupt lock state, not proof of no lock"
        );
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert_eq!(
            crate::account_gate::ensure_unlocked()
                .unwrap_err()
                .message(),
            crate::account_gate::LOCKED_MESSAGE
        );
        assert_eq!(
            state()["has_credential"],
            true,
            "the display is locked too; corruption is never drawn as a first-PIN setup"
        );
        assert!(
            crate::bir_module::module()
                .call("auth_state", &HostArguments::new(vec![]))
                .is_err(),
            "the legacy sign-in read fails closed instead of answering no admin credential"
        );
    }

    /// The upgraded help desk's end state: the older-data claim wrote the owner PIN its own way
    /// (bir-core's `set_owner_pin`, no retirement), so the legacy `app_lock_pin_hash` survives in the
    /// room. `auth_state` must still answer `has_admin_pin: false` — the owner PIN replaces the legacy
    /// credential — or the shell keeps asking the admin to sign in with a PIN that can never verify
    /// again: the lock-out of the upgraded help desk.
    #[test]
    fn auth_state_reads_no_admin_pin_once_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let room = Room::open("user-helpdesk-upgrade-leftover-admin-pin");
        add_taxpayer(ROOT);
        let host = crate::bir_module::module();
        host.call(
            "setup_helpdesk",
            &HostArguments::new(vec![HostValue::Str("1357".into())]),
        )
        .unwrap();
        // The authenticator cell of the same matrix: an older install with admin PIN AND
        // authenticator keeps both rows; both must read as retired once the owner PIN exists.
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("app_totp_secret", "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let before = crate::bir_module::to_json(
            &host
                .call("auth_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        assert_eq!(before["has_admin_pin"], true, "before any owner PIN");
        assert_eq!(before["has_admin_totp"], true, "before any owner PIN");
        // The claim's end state, exactly: the owner PIN lands in the device store through bir-core's
        // own write (no retire_legacy_admin_pin), and the legacy admin PIN hash survives in the room.
        bir_core::owner_lock::set_owner_pin(
            &bir_core::rooms::device_store_here(),
            &room.id,
            "1357",
        )
        .unwrap();
        let leftover = crate::bir_module::with_lock_database(|db| {
            Ok(db
                .get_setting("app_lock_pin_hash")
                .map_err(|error| HostError::new(error.to_string()))?
                .is_some())
        })
        .unwrap();
        assert!(leftover, "the test must replicate the unretired row");
        let after = crate::bir_module::to_json(
            &host
                .call("auth_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        assert_eq!(
            after["has_admin_pin"], false,
            "the owner PIN replaces the legacy admin credential, row or no row"
        );
        assert_eq!(
            after["has_admin_totp"], false,
            "the owner PIN replaces the legacy authenticator too"
        );
        assert_eq!(
            after["mode"], "helpdesk",
            "the room is still the help desk it was"
        );
    }

    /// The attacker matrix over the upgraded help desk's end state (owner PIN written by the claim,
    /// legacy admin rows unretired): every legacy admin verb refuses, the recovery key — the written-down
    /// owner proof, not a sign-in code — still opens the owner room, and a client sign-in changes nothing
    /// of it.
    #[test]
    fn retired_legacy_admin_verbs_refuse_while_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let room = Room::open("user-helpdesk-upgrade-retired-verbs");
        add_taxpayer(ROOT);
        let host = crate::bir_module::module();
        host.call(
            "setup_helpdesk",
            &HostArguments::new(vec![HostValue::Str("1357".into())]),
        )
        .unwrap();
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("app_totp_secret", "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_pin_hash(ROOT, Some(&bir_core::crypto::hash_pin("2222")))
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        bir_core::owner_lock::set_owner_pin(
            &bir_core::rooms::device_store_here(),
            &room.id,
            "1357",
        )
        .unwrap();
        let pin_arg = || HostArguments::new(vec![HostValue::Str("1357".into())]);
        assert_eq!(
            host.call("verify_admin_pin", &pin_arg()).unwrap(),
            HostValue::Bool(false),
            "the legacy admin PIN never verifies while the owner PIN exists"
        );
        let totp_arg = HostArguments::new(vec![HostValue::Str("000000".into())]);
        assert_eq!(
            host.call("verify_admin_totp", &totp_arg).unwrap(),
            HostValue::Bool(false),
            "nor any authenticator code"
        );
        let open_arg = || {
            HostArguments::new(vec![
                HostValue::Str(ROOT.into()),
                HostValue::Str("1357".into()),
            ])
        };
        assert_eq!(
            host.call("open_taxpayer_with_admin_pin", &open_arg())
                .unwrap(),
            HostValue::Bool(false),
            "the admin PIN opens no taxpayer"
        );
        // A client session (the fixture client signs in with its own PIN) is not a way into admin:
        // the session scope stays the client's and auth_state keeps hiding every owner fact.
        let signed = host.call(
            "verify_taxpayer_pin",
            &HostArguments::new(vec![
                HostValue::Str(ROOT.into()),
                HostValue::Str("2222".into()),
            ]),
        );
        assert_eq!(
            signed.unwrap(),
            HostValue::Bool(true),
            "client sign-in itself works"
        );
        crate::bir_module::with_lock_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, ROOT)
        })
        .unwrap();
        let client_state = crate::bir_module::to_json(
            &host
                .call("auth_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        assert!(
            client_state["has_admin_pin"].is_null() && client_state["mode"].is_null(),
            "a client session sees no owner facts, owner PIN or not: {client_state}"
        );
        assert_eq!(
            host.call("verify_admin_pin", &pin_arg()).unwrap(),
            HostValue::Bool(false),
            "and the client session is no admin either"
        );
    }

    /// H4: the owner PIN exists BEFORE the older locked help-desk file is ever claimed
    /// (empty room, PIN 2468, then the claim brings the legacy rows in unretired).
    /// After the relaunch the owner PIN opens the room, the session is admin, and the old
    /// PIN 1357 is nothing anywhere: not the owner PIN, not an admin code.
    #[test]
    fn owner_pin_first_then_helpdesk_claim_leaves_the_old_pin_dead() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let room = Room::open("user-helpdesk-owner-pin-first-h4");
        add_taxpayer(ROOT);
        // The claim's rows land in the room with nothing retired, exactly as the upgrade
        // write leaves them.
        let host = crate::bir_module::module();
        host.call(
            "setup_helpdesk",
            &HostArguments::new(vec![HostValue::Str("1357".into())]),
        )
        .unwrap();
        // And the empty room's owner PIN exists first, exactly as the person set it: 2468,
        // never the legacy file's 1357, because a PIN of its own already stood.
        bir_core::owner_lock::set_owner_pin(
            &bir_core::rooms::device_store_here(),
            &room.id,
            "2468",
        )
        .unwrap();
        let state = crate::bir_module::to_json(
            &host
                .call("auth_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        assert_eq!(state["has_admin_pin"], false, "no admin code is read");
        assert_eq!(state["mode"], "helpdesk");
        assert_eq!(
            host.call(
                "verify_admin_pin",
                &HostArguments::new(vec![HostValue::Str("1357".into())])
            )
            .unwrap(),
            HostValue::Bool(false),
            "1357 is no admin code"
        );
        assert_eq!(
            call("verify_owner_pin", pin("1357")).unwrap(),
            HostValue::Bool(false),
            "1357 is not the owner PIN either"
        );
        assert_eq!(
            call("verify_owner_pin", pin("2468")).unwrap(),
            HostValue::Bool(true),
            "2468 opens the room"
        );
    }

    #[test]
    fn the_first_owner_pin_completes_a_brand_new_account_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let _room = Room::open("user-first-owner-pin-new");
        add_taxpayer(ROOT);
        call("set_owner_pin", pin("0817")).unwrap();
        assert_eq!(
            state()["unlocked"],
            true,
            "the first PIN lands on the frame"
        );
        let host = crate::bir_module::module();
        assert!(
            host.call("list_profiles", &HostArguments::new(vec![]))
                .is_ok(),
            "the frame's first read works after the first PIN"
        );
    }

    #[test]
    fn the_first_owner_pin_completes_without_taking_the_first_run_choice() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let _room = Room::open("user-first-owner-pin-legacy-choice");
        add_taxpayer(ROOT);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("admin_tin_root", ROOT)
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_pin_hash(ROOT, Some(&bir_core::crypto::hash_pin("0817")))
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        call("set_owner_pin", pin("2468")).unwrap();
        let (mode, root) = crate::bir_module::with_lock_database(|db| {
            Ok((
                db.get_setting("access_mode")
                    .map_err(|error| HostError::new(error.to_string()))?,
                db.get_setting("admin_tin_root")
                    .map_err(|error| HostError::new(error.to_string()))?,
            ))
        })
        .unwrap();
        assert_eq!(mode, None, "the first-run choice is still owed");
        assert_eq!(
            root.as_deref(),
            Some(ROOT),
            "admin_tin_root was silently deleted"
        );
        let host = crate::bir_module::module();
        let key = host
            .call(
                "setup_helpdesk",
                &HostArguments::new(vec![HostValue::Str("1234".into())]),
            )
            .unwrap();
        assert!(
            crate::bir_module::to_json(&key)["recovery_key"]
                .as_str()
                .is_some_and(|key| key.contains('-')),
            "the help-desk choice still returns its recovery key: {key:?}"
        );
    }

    #[test]
    fn lock_now_signed_out_is_a_noop() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-lock-signed-out");
        call("set_owner_pin", pin("0817")).unwrap();

        let answer = crate::account_gate::force_locked(|| call("lock_now", vec![]));
        assert_eq!(answer.unwrap(), HostValue::Bool(false));
        assert_eq!(state()["unlocked"], true);
    }

    /// On Android a file panel is another app's screen: the room can lock under it, and open again, before the
    /// file arrives. The page was told "cancelled" at that lock, so the file is not used either.
    #[test]
    fn a_file_that_arrives_after_a_lock_is_not_used_where_the_panel_is_another_app() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-lock-file-panel");
        call("set_owner_pin", pin("0817")).unwrap();
        let picked = |asked_at: Option<u64>, locks_under_the_panel: bool| {
            let future = crate::bir_module::after_path_prompt_asked_at(
                asked_at,
                |answer| {
                    if locks_under_the_panel {
                        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
                        call("verify_owner_pin", pin("0817")).unwrap();
                        assert_eq!(state()["unlocked"], true);
                    }
                    answer(crate::hooks::PathChoice::Picked("backup.zip".into()));
                    true
                },
                |path| Ok(HostValue::Bool(path == std::path::Path::new("backup.zip"))),
            );
            futures::executor::block_on(future.unwrap()).unwrap()
        };

        let asked_at = crate::account_gate::room_lock_generation();
        assert_eq!(picked(Some(asked_at), false), HostValue::Bool(true));
        let late = crate::bir_module::to_json(&picked(Some(asked_at), true));
        assert_eq!(late["kind"], "cancelled");
        // Where the panel is the app's own window, the work itself checks the lock.
        assert_eq!(picked(None, true), HostValue::Bool(true));
    }

    #[test]
    fn lock_now_in_a_client_session_keeps_the_client_scope_and_hides_owner_state() {
        if crate::test_isolation::isolate() {
            return;
        }
        const CLIENT: &str = "000123453";
        let _room = Room::open("user-lock-client-session");
        call("set_owner_pin", pin("0817")).unwrap();
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "helpdesk")
                .map_err(|error| HostError::new(error.to_string()))?;
            crate::client_session::record_taxpayer_sign_in(db, CLIENT)
        })
        .unwrap();

        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some(CLIENT)
        );
        let host = crate::bir_module::module();
        let auth = crate::bir_module::to_json(
            &host
                .call("auth_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        for key in [
            "mode",
            "admin_root",
            "has_admin_pin",
            "has_admin_totp",
            "has_recovery_key",
        ] {
            assert!(auth[key].is_null(), "{key} leaked owner state: {auth}");
        }
    }

    #[test]
    fn biometric_checks_run_off_the_calling_thread() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-biometric-thread");
        hold::HASHED_ON.lock().unwrap().clear();
        call("owner_biometric_state", vec![]).unwrap();
        let ran_on = hold::HASHED_ON.lock().unwrap().clone();
        assert_eq!(ran_on.len(), 1);
        assert_ne!(ran_on[0], std::thread::current().id());
    }

    #[test]
    fn biometric_verbs_fail_closed_without_a_platform_biometric() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-biometric-none");
        assert_eq!(
            call("set_owner_biometrics", vec![HostValue::Bool(true)])
                .unwrap_err()
                .message(),
            owner_lock::OwnerPinError::NoPin.to_string()
        );
        call("set_owner_pin", pin("0817")).unwrap();

        let state = crate::bir_module::to_json(&call("owner_biometric_state", vec![]).unwrap());
        assert_eq!(state["kind"], "none");
        assert_eq!(state["enabled"], false);
        assert_eq!(
            call("set_owner_biometrics", vec![HostValue::Bool(true)])
                .unwrap_err()
                .message(),
            "Biometric unlock is not set up on this device."
        );
        let unlock = crate::bir_module::to_json(&call("unlock_owner_biometric", vec![]).unwrap());
        assert_eq!(unlock["proof"], "unavailable");
        assert_eq!(unlock["unlocked"], false);
        let proof = crate::bir_module::to_json(&call("prove_device_owner", vec![]).unwrap());
        assert_eq!(proof["proof"], "unavailable");
    }

    #[test]
    fn a_device_owner_prompt_alone_never_resets_an_owner_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-device-proof-reset");
        call("set_owner_pin", pin("0817")).unwrap();
        call("lock_now", vec![]).unwrap();
        let proof = futures::executor::block_on(
            prove_device_owner_with(FakeBiometricOs::face(
                b"enrolled",
                OwnerProofResult::Verified,
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(crate::bir_module::to_json(&proof)["proof"], "verified");
        assert_eq!(state()["unlocked"], false);
        assert_eq!(
            call("set_owner_pin", pin("2468")).unwrap_err().message(),
            "Unlock with your current PIN first."
        );
    }

    struct ResetEmailFake;

    impl bir_core::cloud_account::Http for ResetEmailFake {
        fn exchange(
            &mut self,
            request: &bir_core::cloud_account::HttpRequest,
        ) -> Result<bir_core::cloud_account::HttpResponse, bir_core::cloud_account::CloudError>
        {
            const SERVER: &str = "https://api.buwiz.com";
            let path = request.url.trim_start_matches(SERVER);
            let body = match path {
                "/auth/email/start" => {
                    r#"{"request_id":"reset-request","expires_in":300,"resend_after":300,"code_length":6}"#
                }
                "/auth/email/verify" => {
                    r#"{"access_token":"access-reset","refresh_token":"refresh-reset","expires_in":900}"#
                }
                "/me" => r#"{"user_id":"user-account-reset","email":"owner@example.test"}"#,
                _ => {
                    return Err(bir_core::cloud_account::CloudError::Network(format!(
                        "no fake answer for {path}"
                    )));
                }
            };
            Ok(bir_core::cloud_account::HttpResponse {
                status: 200,
                body: body.to_owned(),
            })
        }
    }

    /// The Forgot-PIN proof is a fresh email-code sign-in for the SAME account, through the
    /// real start/verify host path against a mock account server. It is bound to this room,
    /// account, sign-in epoch and lock generation, and it is consumed by the next Set PIN.
    #[test]
    fn a_fresh_same_account_email_code_sign_in_permits_one_locked_pin_reset() {
        crate::test_isolation::run_in_child(
            "owner_lock_module::tests::a_fresh_same_account_email_code_sign_in_permits_one_locked_pin_reset",
            || {
                let _room = Room::open("user-account-reset");
                call("set_owner_pin", pin("0817")).unwrap();
                call("lock_now", vec![]).unwrap();
                assert_eq!(
                    call("set_owner_pin", pin("2468")).unwrap_err().message(),
                    "Unlock with your current PIN first."
                );

                let mut fake = ResetEmailFake;
                crate::cloud_email::start_with(
                    &mut fake,
                    "https://api.buwiz.com",
                    "owner@example.test",
                    1_000,
                )
                .unwrap();
                let checked = crate::cloud_email::verify_with(&mut fake, "246810", 1_010).unwrap();
                assert_eq!(
                    crate::bir_module::to_json(&checked)["outcome"],
                    "approved",
                    "mock host only: the account server's email-code sign-in approved the same account"
                );
                assert_eq!(
                    state()["unlocked"],
                    false,
                    "the email proof itself never opens the room"
                );
                assert_eq!(
                    state()["reset_proven"],
                    true,
                    "the lock state names the fresh account proof"
                );
                call("set_owner_pin", pin("2468")).unwrap();
                assert_eq!(
                    state()["unlocked"],
                    false,
                    "replacing the forgotten PIN still does not reuse the old unlock"
                );
                assert_eq!(
                    state()["reset_proven"],
                    false,
                    "the next Set PIN consumed the proof"
                );
                assert_eq!(
                    call("set_owner_pin", pin("9999")).unwrap_err().message(),
                    "Unlock with your current PIN first.",
                    "the account proof is single-use and the lock generation moved"
                );
                assert_eq!(
                    call("verify_owner_pin", pin("2468")).unwrap(),
                    HostValue::Bool(true)
                );
            },
        );
    }

    #[test]
    fn ordinary_email_sign_in_does_not_restrict_an_unlocked_owner_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-email-proof-reset");
        call("set_owner_pin", pin("0817")).unwrap();
        crate::account_gate::lock_room_unlocked();
        verify_email_code_for_reset(&room);
        assert_eq!(state()["reset_proven"], true);
        assert_eq!(state()["reset_waiting"], false);
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        assert!(crate::account_gate::room_unlocked());
        assert!(
            crate::client_scope::before("list_taxpayers", &HostArguments::new(vec![])).is_ok(),
            "an ordinary email sign-in is not a PIN reset waiting for Set PIN"
        );
    }

    #[test]
    fn ordinary_email_sign_in_does_not_restrict_a_room_without_an_owner_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-email-proof-reset");
        verify_email_code_for_reset(&room);
        assert_eq!(state()["reset_proven"], true);
        assert_eq!(state()["reset_waiting"], false);
        assert!(
            crate::client_scope::before("setup_solo", &HostArguments::new(vec![])).is_ok(),
            "a device that never had a PIN is not locked out by signing in"
        );
    }

    #[test]
    fn ordinary_email_sign_in_does_not_block_a_client_sign_in() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-email-proof-reset");
        write_plain_client_room(&room);
        call("set_owner_pin", pin("0817")).unwrap();
        sign_fixture_client_in();
        crate::account_gate::lock_room_unlocked();
        verify_email_code_for_reset(&room);
        assert_eq!(state()["reset_proven"], true);
        assert_eq!(state()["reset_waiting"], false);
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true),
            "an ordinary sign-in never uses the reset re-entry refusal"
        );
    }

    #[test]
    fn a_fresh_email_sign_in_permits_exactly_one_locked_owner_pin_reset() {
        crate::test_isolation::run_in_child(
            "owner_lock_module::tests::a_fresh_email_sign_in_permits_exactly_one_locked_owner_pin_reset",
            || {
                let room = Room::open("user-email-proof-reset");
                call("set_owner_pin", pin("0817")).unwrap();
                verify_email_code_for_reset(&room);
                call("lock_now", vec![]).unwrap();
                assert_eq!(
                    call("set_owner_pin", pin("2468")).unwrap_err().message(),
                    "Unlock with your current PIN first.",
                    "a proof from before this lock is stale"
                );
                verify_email_code_for_reset(&room);
                call("set_owner_pin", pin("2468")).unwrap();
                assert_eq!(
                    state()["unlocked"],
                    false,
                    "resetting the forgotten PIN never reuses the old unlock"
                );
                assert_eq!(
                    call("set_owner_pin", pin("1357")).unwrap_err().message(),
                    "Unlock with your current PIN first.",
                    "the account proof is single use"
                );
                assert_eq!(
                    call("verify_owner_pin", pin("2468")).unwrap(),
                    HostValue::Bool(true)
                );
            },
        );
    }

    /// Once an owner PIN exists, the legacy admin/root PIN is not a second owner credential:
    /// adoption removes it, replacement never revives it, and every owner path refuses the old PIN.
    #[test]
    fn an_owner_pin_retires_the_legacy_admin_pin_on_every_owner_path() {
        if crate::test_isolation::isolate() {
            return;
        }
        const ROOT: &str = "123456788";
        let _room = Room::open("user-owner-pin-retires-legacy");
        crate::bir_module::with_database(|db| {
            db.create_taxpayer(bir_core::tax_profile::NewTaxpayer {
                tin_root: ROOT.into(),
                name: "Example Trading Corp".into(),
                taxpayer_type: bir_core::profile::TaxpayerType::Corporation,
                birth_date: None,
                head_office: bir_core::tax_profile::BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "1 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000000".into(),
                    email: "office@example.com".into(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting("admin_tin_root", ROOT)
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting("access_mode", "solo")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_pin_hash(ROOT, Some(&bir_core::crypto::hash_pin("0817")))
                .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();

        // The legacy credential is adopted once as the owner PIN, then the owner changes it.
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        call("set_owner_pin", pin("2468")).unwrap();
        assert_eq!(
            crate::bir_module::with_lock_database(|db| {
                Ok(db
                    .taxpayer_credentials(ROOT)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .pin_hash)
            })
            .unwrap(),
            None,
            "adoption/replacement clears the legacy taxpayer PIN hash"
        );
        call("lock_now", vec![]).unwrap();

        let host = crate::bir_module::module();
        let arguments = |values: Vec<HostValue>| HostArguments::new(values);
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(false),
            "the old owner PIN is refused by the owner verb"
        );
        assert_eq!(
            host.call(
                "verify_admin_pin",
                &arguments(vec![HostValue::Str("0817".into())])
            )
            .unwrap(),
            HostValue::Bool(false),
            "the old legacy PIN is refused by verify_admin_pin"
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "verify_admin_pin did not unlock"
        );
        assert_eq!(
            host.call(
                "sign_in_taxpayer_pin",
                &arguments(vec![
                    HostValue::Str(ROOT.into()),
                    HostValue::Str("0817".into())
                ])
            )
            .unwrap(),
            HostValue::Bool(false),
            "the old root PIN is refused by taxpayer sign-in"
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "taxpayer sign-in did not unlock"
        );
        assert_eq!(
            call("verify_owner_pin", pin("2468")).unwrap(),
            HostValue::Bool(true),
            "the replacement owner PIN still opens the room"
        );
    }

    struct FakeBiometricOs {
        check: crate::hooks::BiometricCheck,
        proof: OwnerProofResult,
        held: Option<std::sync::Arc<(Mutex<bool>, std::sync::Condvar)>>,
        entered: Option<std::sync::mpsc::Sender<()>>,
        park: bool,
    }

    impl FakeBiometricOs {
        fn face(state: &[u8], proof: OwnerProofResult) -> std::sync::Arc<Self> {
            std::sync::Arc::new(Self {
                check: crate::hooks::BiometricCheck {
                    kind: BiometricKind::FaceId,
                    apple_domain_state: Some(state.to_vec()),
                },
                proof,
                held: None,
                entered: None,
                park: false,
            })
        }

        fn windows(proof: OwnerProofResult) -> std::sync::Arc<Self> {
            std::sync::Arc::new(Self {
                check: crate::hooks::BiometricCheck {
                    kind: BiometricKind::WindowsHello,
                    apple_domain_state: None,
                },
                proof,
                held: None,
                entered: None,
                park: false,
            })
        }

        fn held(
            self: std::sync::Arc<Self>,
        ) -> (
            std::sync::Arc<Self>,
            std::sync::Arc<(Mutex<bool>, std::sync::Condvar)>,
            std::sync::mpsc::Receiver<()>,
        ) {
            let hold = std::sync::Arc::new((Mutex::new(true), std::sync::Condvar::new()));
            let (entered, entered_rx) = std::sync::mpsc::channel();
            let fake = std::sync::Arc::new(Self {
                check: self.check.clone(),
                proof: self.proof,
                held: Some(hold.clone()),
                entered: Some(entered),
                park: false,
            });
            (fake, hold, entered_rx)
        }

        fn parked(self: std::sync::Arc<Self>) -> std::sync::Arc<Self> {
            let fake = std::sync::Arc::new(Self {
                check: self.check.clone(),
                proof: self.proof,
                held: None,
                entered: None,
                park: true,
            });
            fake
        }
    }

    impl BiometricOs for FakeBiometricOs {
        fn check(&self) -> crate::hooks::BiometricCheck {
            self.check.clone()
        }

        fn prove_biometric(&self, _reason: &str) -> OwnerProofResult {
            if self.park {
                loop {
                    std::thread::park();
                }
            }
            if let Some(entered) = &self.entered {
                let _ = entered.send(());
            }
            if let Some(held_pair) = &self.held {
                let (held, released) = &**held_pair;
                let mut held = held.lock().unwrap();
                while *held {
                    held = released.wait(held).unwrap();
                }
            }
            self.proof
        }

        fn prove_device_owner(&self, _reason: &str) -> OwnerProofResult {
            self.proof
        }
    }

    fn release_hold(hold: &std::sync::Arc<(Mutex<bool>, std::sync::Condvar)>) {
        *hold.0.lock().unwrap() = false;
        hold.1.notify_all();
    }

    fn enable_face_biometrics(room: &RoomId) {
        owner_lock::set_owner_biometrics(
            &bir_core::rooms::device_store_here(),
            room,
            true,
            Some(b"face-state"),
        )
        .unwrap();
    }

    fn enable_windows_biometrics(room: &RoomId) {
        owner_lock::set_owner_biometrics(&bir_core::rooms::device_store_here(), room, true, None)
            .unwrap();
    }

    #[test]
    fn a_verified_biometric_unlocks_the_same_account_when_switched_on() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-verified");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os = FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["proof"], "verified");
        assert_eq!(answer["unlocked"], true);
        assert_eq!(state()["unlocked"], true);
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
    }

    #[test]
    fn a_windows_hello_proof_in_a_stale_client_session_ends_it_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-windows-hello-client-exit");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_windows_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        crate::bir_module::with_lock_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "000123453")
        })
        .unwrap();
        let os = FakeBiometricOs::windows(OwnerProofResult::Verified);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["proof"], "verified");
        assert_eq!(answer["unlocked"], false);
        assert_eq!(answer["client_ended"], true);
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn a_cancelled_biometric_in_a_client_session_neither_clears_nor_unlocks() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-windows-hello-client-cancelled");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_windows_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        crate::bir_module::with_lock_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "000123453")
        })
        .unwrap();
        let os = FakeBiometricOs::windows(OwnerProofResult::Cancelled);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["proof"], "cancelled");
        assert_eq!(answer["unlocked"], false);
        assert_eq!(answer["client_ended"], false);
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453"),
            "a cancelled proof cleared the client record"
        );
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn a_device_owner_proof_in_a_client_session_ends_it_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-device-proof-client-exit");
        call("set_owner_pin", pin("0817")).unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        crate::bir_module::with_lock_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, "000123453")
        })
        .unwrap();
        let proof = futures::executor::block_on(
            prove_device_owner_with(FakeBiometricOs::face(
                b"face-state",
                OwnerProofResult::Verified,
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(crate::bir_module::to_json(&proof)["proof"], "verified");
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn lock_screen_biometric_verbs_need_sign_in_not_room_unlock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-biometric-lock-screen-gate");
        call("set_owner_pin", pin("0817")).unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os: Arc<dyn BiometricOs> =
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Unavailable);
        let state_answer =
            futures::executor::block_on(owner_biometric_state_with(os.clone()).unwrap()).unwrap();
        assert_eq!(crate::bir_module::to_json(&state_answer)["kind"], "face_id");
        let proof = futures::executor::block_on(prove_device_owner_with(os).unwrap()).unwrap();
        assert_eq!(crate::bir_module::to_json(&proof)["proof"], "unavailable");
        let set = set_owner_biometrics_with(
            &HostArguments::new(vec![HostValue::Bool(true)]),
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified),
        )
        .and_then(|future| futures::executor::block_on(future))
        .unwrap_err();
        assert_eq!(set.message(), "Unlock with your PIN first.");
    }

    #[test]
    fn a_verified_biometric_without_the_switch_unlocks_nothing() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-biometric-switch-off");
        call("set_owner_pin", pin("0817")).unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os = FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["unlocked"], false);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn a_changed_apple_enrolment_refuses_and_turns_the_switch_off() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-enrolment");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os = FakeBiometricOs::face(b"other-face", OwnerProofResult::Verified);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["unlocked"], false);
        let lock = owner_lock::owner_lock(&bir_core::rooms::device_store_here(), &room.id)
            .unwrap()
            .unwrap();
        assert!(!lock.biometrics_on);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn an_unavailable_biometric_proof_refuses_the_unlock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-unavailable");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os = FakeBiometricOs::face(b"face-state", OwnerProofResult::Unavailable);
        let answer = futures::executor::block_on(unlock_owner_biometric_with(os).unwrap()).unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["proof"], "unavailable");
        assert_eq!(answer["unlocked"], false);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn a_biometric_proof_after_a_new_lock_unlocks_nothing() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-lock-race");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let (os, hold, entered) =
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified).held();
        let answer = unlock_owner_biometric_with(os).unwrap();
        entered
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        release_hold(&hold);
        let answer = crate::bir_module::to_json(&futures::executor::block_on(answer).unwrap());
        assert_eq!(answer["proof"], "verified");
        assert_eq!(answer["unlocked"], false);
        assert_eq!(state()["unlocked"], false);
    }

    #[test]
    fn a_biometric_proof_after_another_account_opens_unlocks_nothing() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-account-race");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let (os, hold, entered) =
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified).held();
        let answer = unlock_owner_biometric_with(os).unwrap();
        entered
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        bir_core::db::set_open_room_database(Some(
            room._folder
                .path()
                .join("rooms")
                .join("another-room")
                .join("bir_data.db"),
        ));
        release_hold(&hold);
        let answer = crate::bir_module::to_json(&futures::executor::block_on(answer).unwrap());
        assert_eq!(answer["proof"], "verified");
        assert_eq!(answer["unlocked"], false);
        assert!(!is_unlocked(&room.id));
    }

    #[test]
    fn a_stuck_biometric_prompt_never_stalls_the_pin_worker() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-stuck");
        call("set_owner_pin", pin("0817")).unwrap();
        enable_face_biometrics(&room.id);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        let os = FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified).parked();
        let answer = unlock_owner_biometric_with(os).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        drop(answer);
    }

    #[test]
    fn set_biometrics_rechecks_the_lock_and_account_after_the_prompt() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-set-race");
        call("set_owner_pin", pin("0817")).unwrap();
        let (os, hold, entered) =
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified).held();
        let answer =
            set_owner_biometrics_with(&HostArguments::new(vec![HostValue::Bool(true)]), os)
                .unwrap();
        entered
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        release_hold(&hold);
        let answer = crate::bir_module::to_json(&futures::executor::block_on(answer).unwrap());
        assert_eq!(answer["enabled"], false);
        let lock = owner_lock::owner_lock(&bir_core::rooms::device_store_here(), &room.id)
            .unwrap()
            .unwrap();
        assert!(!lock.biometrics_on);
    }

    #[test]
    fn set_biometrics_rechecks_the_account_after_the_prompt() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-biometric-set-account-race");
        call("set_owner_pin", pin("0817")).unwrap();
        let (os, hold, entered) =
            FakeBiometricOs::face(b"face-state", OwnerProofResult::Verified).held();
        let answer =
            set_owner_biometrics_with(&HostArguments::new(vec![HostValue::Bool(true)]), os)
                .unwrap();
        entered
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        bir_core::db::set_open_room_database(Some(
            room._folder
                .path()
                .join("rooms")
                .join("another-room")
                .join("bir_data.db"),
        ));
        release_hold(&hold);
        let answer = crate::bir_module::to_json(&futures::executor::block_on(answer).unwrap());
        assert_eq!(answer["enabled"], false);
        let lock = owner_lock::owner_lock(&bir_core::rooms::device_store_here(), &room.id)
            .unwrap()
            .unwrap();
        assert!(!lock.biometrics_on);
    }

    #[test]
    fn the_owner_verbs_set_verify_and_lock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-verbs");
        let before = state();
        assert_eq!(before["room_open"], true);
        assert_eq!(before["has_pin"], false);
        assert_eq!(before["unlocked"], true, "no PIN, nothing to unlock (N5)");
        assert_eq!(
            call("lock_now", vec![]).unwrap(),
            HostValue::Bool(false),
            "lock_now does nothing in a room with no lock"
        );
        assert!(call("set_owner_pin", pin("12345")).is_err());

        call("set_owner_pin", pin("0817")).unwrap();
        let set = state();
        assert_eq!(set["has_pin"], true);
        assert!(set["set_at"].is_string());
        assert_eq!(set["unlocked"], true);
        assert!(owner_pin_unlocked_for_settings().unwrap());

        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert_eq!(state()["unlocked"], false, "the lock is recorded");
        assert!(
            !owner_pin_unlocked_for_settings().unwrap(),
            "lock_now turns the owner-unlocked seam false"
        );
        assert_eq!(
            crate::account_gate::ensure_unlocked()
                .unwrap_err()
                .message(),
            crate::account_gate::LOCKED_MESSAGE,
            "the host enforces the recorded lock"
        );
        assert_eq!(
            call("set_owner_pin", pin("2468")).unwrap_err().message(),
            "Unlock with your current PIN first."
        );
        assert_eq!(
            call("verify_owner_pin", pin("0000")).unwrap(),
            HostValue::Bool(false)
        );
        assert_eq!(state()["failures"], 1.0);
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        let open = state();
        assert_eq!(open["unlocked"], true);
        assert!(owner_pin_unlocked_for_settings().unwrap());
        assert_eq!(open["failures"], 0.0);
        assert!(
            crate::account_gate::ensure_unlocked().is_ok(),
            "positive control"
        );

        // Six wrong in a row: the sixth says how long, and even the right PIN waits.
        for _ in 0..5 {
            assert_eq!(
                call("verify_owner_pin", pin("0000")).unwrap(),
                HostValue::Bool(false)
            );
        }
        let sixth = call("verify_owner_pin", pin("0000")).unwrap_err();
        assert!(
            sixth.message().contains("Try again in 1:00."),
            "{}",
            sixth.message()
        );
        assert!(call("verify_owner_pin", pin("0817")).is_err());
        let waiting = state();
        assert_eq!(waiting["failures"], 6.0);
        assert!(waiting["wait_secs"].as_f64().unwrap() > 50.0);

        // The PIN in device.db is Argon2id.
        let store = bir_core::rooms::device_store_here();
        let phc = owner_lock::owner_lock(&store, &room.id)
            .unwrap()
            .unwrap()
            .pin_phc
            .unwrap();
        assert!(phc.starts_with("$argon2id$"), "{phc}");
    }

    #[test]
    fn a_practice_first_pin_registers_the_open_room_and_unlocks_after_relaunch() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open_practice_without_row("practice-user-first-pin");
        let store = bir_core::rooms::device_store_here();
        assert!(
            store
                .with(false, |store| store.room(&room.id))
                .unwrap()
                .flatten()
                .is_none(),
            "red-first setup: the practice lookup wrote no row"
        );

        call("set_owner_pin", pin("0817")).unwrap();

        assert!(
            store
                .with(false, |store| store.room(&room.id))
                .unwrap()
                .flatten()
                .is_some(),
            "the first PIN registered the session's own practice room"
        );
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        room.reopen();
        assert_eq!(state()["has_pin"], true);
        assert_eq!(state()["unlocked"], false, "the reopen reads a locked room");
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
    }

    #[test]
    fn closing_the_room_forgets_the_owner_unlock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-close");
        call("set_owner_pin", pin("0817")).unwrap();
        assert!(
            crate::account_gate::ensure_unlocked().is_ok(),
            "positive control"
        );

        crate::account_gate::clear_room_unlocked();

        assert_eq!(state()["unlocked"], false);
        assert_eq!(
            crate::account_gate::ensure_unlocked()
                .unwrap_err()
                .message(),
            crate::account_gate::LOCKED_MESSAGE
        );
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        assert!(
            crate::account_gate::ensure_unlocked().is_ok(),
            "positive control"
        );
    }

    #[test]
    fn with_no_room_open_the_verbs_say_so() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::open_room::room_test_turn();
        bir_core::db::set_open_room_database(None);
        bir_core::rooms::use_ephemeral_device_store();
        assert_eq!(state()["room_open"], false);
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(false));
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap_err().message(),
            NO_ROOM
        );
        assert_eq!(
            call("set_owner_pin", pin("0817")).unwrap_err().message(),
            NO_ROOM
        );
        bir_core::rooms::forget_ephemeral_device_store();
    }

    /// The hash runs on its own thread: with that thread held before it hashes, the verb's synchronous half has
    /// already returned to the engine and its answer is still pending; released, it answers, and every hash ran
    /// on a thread that is not the engine's.
    #[test]
    fn the_hash_runs_off_the_engine_thread() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-thread");
        let module = register(HostModule::new("bir"));
        let engine = std::thread::current().id();

        for (verb, typed, answer) in [
            ("set_owner_pin", "0817", HostValue::Null),
            ("verify_owner_pin", "0817", HostValue::Bool(true)),
        ] {
            let release = Hold::on();
            let started = std::time::Instant::now();
            let mut future = module
                .begin(verb, &HostArguments::new(pin(typed)))
                .expect("the synchronous half");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(1),
                "{verb}: the engine did not wait"
            );
            let waker = futures::task::noop_waker();
            let mut context = std::task::Context::from_waker(&waker);
            assert!(
                future.as_mut().poll(&mut context).is_pending(),
                "{verb}: no answer while the hash thread is held"
            );
            drop(release);
            assert_eq!(
                futures::executor::block_on(future).unwrap(),
                answer,
                "{verb}"
            );
        }
        let hashed_on = hold::HASHED_ON.lock().unwrap();
        assert!(!hashed_on.is_empty());
        assert!(hashed_on.iter().all(|thread| *thread != engine));
    }

    #[test]
    fn verify_owner_pin_reports_a_lock_that_refuses_the_unlock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-verify-lock-refusal");
        call("set_owner_pin", pin("0817")).unwrap();
        let module = register(HostModule::new("bir"));
        let release = Hold::on();
        let future = module
            .begin("verify_owner_pin", &HostArguments::new(pin("0817")))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        drop(release);
        assert_eq!(
            futures::executor::block_on(future).unwrap(),
            HostValue::Bool(false),
            "a correct PIN whose unlock is refused answers false, not success"
        );
        assert_eq!(state()["unlocked"], false);
    }

    /// Holds the worker before its next hash until dropped.
    struct Hold;

    impl Hold {
        fn on() -> Self {
            *hold::HELD.0.lock().unwrap() = true;
            Hold
        }
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            let (held, released) = &hold::HELD;
            *held.lock().unwrap() = false;
            released.notify_all();
        }
    }

    fn owner_failures(room: &Room) -> i64 {
        bir_core::rooms::device_store_here()
            .with(false, |store| store.attempts(&AttemptKey::owner(&room.id)))
            .unwrap()
            .unwrap()
            .failures
    }

    /// I1 at the verbs: twenty `verify_owner_pin` calls sent together from 5 wrong in a row. The worker checks them
    /// one after another: the first is the 6th miss and starts the wait, the rest answer it. No yes/no answer comes
    /// back, and the count stops at 6.
    #[test]
    fn twenty_verifies_sent_together_stop_at_the_wait() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-burst");
        call("set_owner_pin", pin("0817")).unwrap();
        for _ in 0..5 {
            assert_eq!(
                call("verify_owner_pin", pin("0000")).unwrap(),
                HostValue::Bool(false)
            );
        }
        let module = register(HostModule::new("bir"));
        let futures: Vec<_> = {
            let _held = Hold::on();
            (0..20)
                .map(|_| {
                    module
                        .begin("verify_owner_pin", &HostArguments::new(pin("0000")))
                        .unwrap()
                })
                .collect()
        };
        let answers: Vec<HostResult> = futures
            .into_iter()
            .map(futures::executor::block_on)
            .collect();
        assert!(answers.iter().all(|answer| answer.is_err()), "{answers:?}");
        assert!(answers.iter().all(|answer| {
            answer
                .as_ref()
                .unwrap_err()
                .message()
                .contains("Try again in")
        }));
        assert_eq!(owner_failures(&room), 6);
        assert!(state()["wait_secs"].as_f64().unwrap() > 50.0);
    }

    /// N7 and F2: a lock that comes in after a set or a check was queued wins. The set stores no PIN and says the
    /// device was locked; the check still answers, but the room stays locked.
    #[test]
    fn a_lock_during_the_hash_wins() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = Room::open("user-lock-race");
        call("set_owner_pin", pin("0817")).unwrap();
        assert_eq!(state()["unlocked"], true);
        let set_at = state()["set_at"].clone();
        let module = register(HostModule::new("bir"));

        let held = Hold::on();
        let set = module
            .begin("set_owner_pin", &HostArguments::new(pin("2468")))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        drop(held);
        let refused = futures::executor::block_on(set).unwrap_err();
        assert!(
            refused.message().contains("was locked"),
            "{}",
            refused.message()
        );
        let after_set = state();
        assert_eq!(after_set["unlocked"], false, "the lock won over the set");
        assert_eq!(after_set["set_at"], set_at, "no PIN was stored");

        let held = Hold::on();
        let check = module
            .begin("verify_owner_pin", &HostArguments::new(pin("2468")))
            .unwrap();
        drop(held);
        assert_eq!(
            futures::executor::block_on(check).unwrap(),
            HostValue::Bool(false),
            "the PIN asked for after the lock was never stored"
        );

        let held = Hold::on();
        let check = module
            .begin("verify_owner_pin", &HostArguments::new(pin("0817")))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        drop(held);
        assert_eq!(
            futures::executor::block_on(check).unwrap(),
            HostValue::Bool(false),
            "the matching PIN reports the refused unlock"
        );
        assert_eq!(state()["unlocked"], false, "the lock won over the check");
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
        assert_eq!(state()["unlocked"], true);
    }

    /// I2 under a running app (Unix, where an open file can be deleted): device.db and its -wal/-shm go WHILE
    /// the host holds its connection. The state reads `store_lost`, never an answer from the unlinked file.
    #[cfg(unix)]
    #[test]
    fn a_device_db_deleted_under_the_held_connection_reads_lost() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-lost-held");
        call("set_owner_pin", pin("0817")).unwrap();
        let layout = Layout::at(room._folder.path());
        assert!(
            bir_core::rooms::device_store_is_held(&layout),
            "the PIN's write left its connection held"
        );
        std::fs::remove_file(layout.device_db()).unwrap();
        for file in ["device.db-wal", "device.db-shm"] {
            match std::fs::remove_file(room._folder.path().join(file)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("{file} was not removed: {error}"),
            }
        }
        let lost = state();
        assert_eq!(lost["store_lost"], true);
        assert_eq!(lost["unlocked"], false);
        assert!(
            call("set_owner_pin", pin("2468"))
                .unwrap_err()
                .message()
                .contains("lock was lost")
        );
        assert!(
            !room._folder.path().join("device.db").exists(),
            "nothing made it again silently"
        );
    }

    /// I2: with device.db gone while the room's folder is on disk, the state reads `store_lost`, never "no PIN,
    /// unlocked"; no PIN may be set, a check is refused, and `lock_now` locks.
    ///
    /// The loss is made as it can happen on every system: the app's held connection is closed first (a stop and
    /// a relaunch), then the files go. On Windows an open SQLite file cannot be deleted, so under a running app
    /// device.db never goes missing; the case that matters there is a loss between runs, which this is. Each
    /// delete is checked, so a delete that silently fails can no longer pass for a loss.
    #[test]
    fn a_lost_device_db_reads_lost_and_refuses_a_set() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-lost");
        call("set_owner_pin", pin("0817")).unwrap();
        bir_core::rooms::release_held_device_store(&Layout::at(room._folder.path()));
        for file in ["device.db", "device.db-wal", "device.db-shm"] {
            match std::fs::remove_file(room._folder.path().join(file)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("{file} was not removed: {error}"),
            }
        }
        assert!(
            !room._folder.path().join("device.db").exists(),
            "the store is gone"
        );
        let lost = state();
        assert_eq!(lost["store_lost"], true);
        assert_eq!(lost["has_pin"], false);
        assert_eq!(lost["unlocked"], false);
        assert!(
            call("set_owner_pin", pin("2468"))
                .unwrap_err()
                .message()
                .contains("lock was lost")
        );
        assert!(call("verify_owner_pin", pin("0817")).is_err());
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert!(
            !room._folder.path().join("device.db").exists(),
            "nothing made it again silently"
        );
    }

    fn write_first_pin_claim(room: &Room, unlocked_by: bir_core::legacy_claim::UnlockedBy) {
        let mut record = bir_core::legacy_claim::Record::default();
        record.room = Some(room.id.as_str().to_owned());
        record.os_login_used = unlocked_by == bir_core::legacy_claim::UnlockedBy::ComputerLogin;
        record.unlocked_by = Some(unlocked_by);
        record.step = bir_core::legacy_claim::Step::Fixed;
        let raw = serde_json::to_string(&record).unwrap();
        let conn = rusqlite::Connection::open(Layout::at(room._folder.path()).device_db()).unwrap();
        conn.execute(
            "INSERT INTO migration (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![bir_core::legacy_claim::RECORD_KEY, raw],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, NULL, NULL)
             ON CONFLICT(room_id) DO NOTHING",
            params![room.id.as_str()],
        )
        .unwrap();
    }

    fn write_first_pin_client_room() {
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "helpdesk")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting("client_handoff", "1")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))?;
            db.create_taxpayer(bir_core::tax_profile::NewTaxpayer {
                tin_root: "000123453".into(),
                name: "Client Example Corp".into(),
                taxpayer_type: bir_core::profile::TaxpayerType::Corporation,
                birth_date: None,
                head_office: bir_core::tax_profile::BranchFacts {
                    rdo_code: "043".into(),
                    registered_address: "2 Sample Road, Makati".into(),
                    zip_code: "1200".into(),
                    phone: "0280000001".into(),
                    email: "books@example.com".into(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_pin_hash("000123453", Some(&bir_core::crypto::hash_pin("4321")))
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
    }

    fn sign_fixture_client_in() {
        let bir = crate::bir_module::module();
        assert_eq!(
            bir.call(
                "sign_in_taxpayer_pin",
                &HostArguments::new(vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("4321".into()),
                ]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );
    }

    fn sign_first_pin_client_in(room: &Room) {
        write_first_pin_client_room();
        sign_fixture_client_in();
        // The record predates the completed older-data claim in these fixtures: the claim row lands after it.
        write_first_pin_claim(room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        assert!(crate::client_session::client_session_active_here());
        assert!(crate::account_gate::room_unlocked());
    }

    const COMPUTER_LOGIN_COMPILED: bool = cfg!(any(target_os = "macos", target_os = "windows"));
    const DEVICE_PROOF_PLATFORM: bool = cfg!(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "ios"
    ));

    fn assert_first_pin_client_locked() {
        assert_eq!(
            crate::account_gate::client_scope().unwrap(),
            None,
            "the owner proof did not end the client session"
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "the owner proof left the room open"
        );
        assert!(crate::account_gate::ensure_unlocked().is_err());
    }

    fn assert_first_pin_client_proof_state() {
        assert_first_pin_client_locked();
        assert_eq!(state()["first_pin_proof_proven"], true);
    }

    /// The end state of a locked older file opened with its recovery key: the claim record is durable,
    /// the owner-lock row has no PIN, and the room itself has no counted credential. The first owner PIN
    /// must not be writable by a fresh process until one fresh proof is given; the proof itself must not
    /// open the filing data.
    #[test]
    fn first_pin_after_a_locked_recovery_key_claim_needs_a_fresh_proof() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-proof-recovery");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();

        let before = state();
        assert_eq!(before["first_pin_proof_required"], true);
        assert_eq!(before["first_pin_proof_proven"], false);
        assert_eq!(before["recovery_key"], true);
        assert_eq!(before["unlocked"], false);
        assert!(crate::account_gate::ensure_unlocked().is_err());
        assert!(
            call("set_owner_pin", pin("2468"))
                .unwrap_err()
                .message()
                .contains("Prove this older data is yours")
        );

        let bir = crate::bir_module::module();
        let wrong = bir
            .call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("0000-0000-0000-0000".into())]),
            )
            .unwrap();
        assert_eq!(wrong, HostValue::Bool(false));
        assert_eq!(state()["first_pin_proof_proven"], false);

        let right = bir
            .call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap();
        assert_eq!(right, HostValue::Bool(true));
        let proven = state();
        assert_eq!(proven["first_pin_proof_proven"], true);
        assert_eq!(
            proven["unlocked"], false,
            "the proof is not filing-data access"
        );
        assert!(crate::account_gate::ensure_unlocked().is_err());

        call("set_owner_pin", pin("2468")).unwrap();
        let after = state();
        assert_eq!(after["has_pin"], true);
        assert_eq!(after["unlocked"], true);
    }

    /// No record is the ordinary room of today; a broken record fails closed instead.
    #[test]
    fn first_pin_proof_record_missing_is_free_and_broken_is_required() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-proof-record");
        assert_eq!(state()["first_pin_proof_required"], false);

        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "INSERT INTO migration (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![bir_core::legacy_claim::RECORD_KEY, "not json"],
            )
            .unwrap();
        assert_eq!(state()["first_pin_proof_required"], true);
    }

    #[test]
    fn first_pin_lock_between_proof_and_set_cannot_reuse_the_proof() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-lock-race");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let bir = crate::bir_module::module();
        assert_eq!(
            bir.call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );

        let module = register(HostModule::new("bir"));
        let held = Hold::on();
        let set = module
            .begin("set_owner_pin", &HostArguments::new(pin("2468")))
            .unwrap();
        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        drop(held);
        let error = futures::executor::block_on(set).unwrap_err();
        assert!(error.message().contains("locked"), "{}", error.message());
        assert_eq!(state()["has_pin"], false);
        assert!(
            call("set_owner_pin", pin("2468"))
                .unwrap_err()
                .message()
                .contains("Prove this older data is yours"),
            "the interrupted proof was not reusable"
        );
    }

    #[test]
    fn first_pin_email_proof_expiry_only_refuses_and_broken_record_email_passes() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-email-proof-reset");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::Authenticator);
        verify_email_code_for_reset(&room);
        assert_eq!(state()["first_pin_proof_proven"], true);
        if let Some(proof) = ACCOUNT_SIGN_IN_PROOF
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_mut()
        {
            proof.at = proof
                .at
                .checked_sub(std::time::Duration::from_secs(601))
                .unwrap();
        }
        assert_eq!(state()["first_pin_proof_proven"], false);
        assert!(
            call("set_owner_pin", pin("2468"))
                .unwrap_err()
                .message()
                .contains("Prove this older data is yours")
        );

        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "UPDATE migration SET value = 'not json' WHERE key = ?1",
                params![bir_core::legacy_claim::RECORD_KEY],
            )
            .unwrap();
        verify_email_code_for_reset(&room);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(state()["first_pin_proof_proven"], true);
        call("set_owner_pin", pin("2468")).unwrap();
        assert_eq!(state()["unlocked"], true);
    }

    #[test]
    fn first_pin_proof_facts_are_redacted_in_a_client_session() {
        if crate::test_isolation::isolate() {
            return;
        }
        const CLIENT: &str = "000123453";
        let room = Room::open("user-first-pin-client-redaction");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "helpdesk")
                .map_err(|error| HostError::new(error.to_string()))?;
            crate::client_session::record_taxpayer_sign_in(db, CLIENT)
        })
        .unwrap();
        let host = crate::bir_module::module();
        let redacted = crate::bir_module::to_json(
            &host
                .call("owner_lock_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        for key in [
            "first_pin_proof_required",
            "first_pin_proof_proven",
            "recovery_key",
            "device_proof",
        ] {
            assert!(redacted[key].is_null(), "{key} leaked: {redacted}");
        }
        assert!(
            host.begin("set_owner_pin", &HostArguments::new(pin("2468")))
                .is_err(),
            "a client session cannot reach the owner PIN writer"
        );
    }

    #[test]
    fn first_pin_device_proof_is_not_offered_where_the_upgrade_page_would_not_offer_it() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-no-device-proof");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::ComputerLogin);
        let state = state();
        assert_eq!(state["first_pin_proof_required"], true);
        assert_eq!(
            state["device_proof"], false,
            "the claim already used the one device-login fallback"
        );
    }

    #[test]
    fn first_pin_two_queued_sets_cannot_share_one_proof() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-two-sets");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let bir = crate::bir_module::module();
        assert_eq!(
            bir.call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );
        let module = register(HostModule::new("bir"));
        let held = Hold::on();
        let first = module
            .begin("set_owner_pin", &HostArguments::new(pin("2468")))
            .unwrap();
        let second = module
            .begin("set_owner_pin", &HostArguments::new(pin("1357")))
            .unwrap();
        drop(held);
        futures::executor::block_on(first).unwrap();
        let reused = futures::executor::block_on(second).unwrap_err();
        assert!(
            reused.message().contains("Prove this older data is yours"),
            "{}",
            reused.message()
        );
        assert_eq!(state()["unlocked"], true);
    }

    #[test]
    fn first_pin_after_the_first_pin_the_owner_verbs_unlock_again() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct OsYes;
        impl crate::hooks::Hooks for OsYes {
            fn os_authenticate(&self, _reason: &str) -> bool {
                true
            }
        }
        crate::hooks::install_hooks(OsYes);

        let room = Room::open("user-first-pin-post-pin-verbs");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let bir = crate::bir_module::module();
        assert_eq!(
            bir.call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );
        assert!(!crate::account_gate::room_unlocked());

        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "the claim process's own owner unlock is the positive control"
        );
        call("set_owner_pin", pin("2468")).unwrap();
        assert_eq!(state()["first_pin_proof_required"], false);
        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "UPDATE migration SET value = 'not json' WHERE key = ?1",
                params![bir_core::legacy_claim::RECORD_KEY],
            )
            .unwrap();

        assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
        assert_eq!(
            bir.call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );
        assert!(
            crate::account_gate::room_unlocked(),
            "the recovery key is an ordinary owner unlock once the owner PIN exists"
        );

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            assert_eq!(call("lock_now", vec![]).unwrap(), HostValue::Bool(true));
            let answer = futures::executor::block_on(
                bir.begin(
                    "mac_login",
                    &HostArguments::new(vec![HostValue::Str("unlock".into())]),
                )
                .unwrap(),
            )
            .unwrap();
            assert_eq!(answer, HostValue::Bool(true));
            assert!(
                crate::account_gate::room_unlocked(),
                "the device login is an ordinary owner unlock once the owner PIN exists"
            );
        }
    }

    #[test]
    fn first_pin_client_handoff_and_a_client_record_can_exist_before_the_first_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-reachability");
        sign_first_pin_client_in(&room);
        let handoff = crate::bir_module::to_json(
            &crate::bir_module::module()
                .call("client_handoff_state", &HostArguments::new(vec![]))
                .unwrap(),
        );
        assert_eq!(handoff["enabled"], true);
        assert_eq!(handoff["client_active"], true);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(state()["has_pin"], false);
    }

    #[test]
    fn first_pin_recovery_proof_in_a_client_session_ends_it_locked_before_recording() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-recovery");
        sign_first_pin_client_in(&room);
        let answer = crate::bir_module::module()
            .call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap();
        assert_eq!(answer, HostValue::Bool(true));
        assert_first_pin_client_proof_state();
    }

    #[test]
    fn first_pin_mac_login_is_refused_in_a_client_session() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct OsYes;
        impl crate::hooks::Hooks for OsYes {
            fn os_authenticate(&self, _reason: &str) -> bool {
                true
            }
        }
        crate::hooks::install_hooks(OsYes);

        let room = Room::open("user-first-pin-client-mac-login");
        sign_first_pin_client_in(&room);
        let answer = crate::bir_module::module().begin(
            "mac_login",
            &HostArguments::new(vec![HostValue::Str("unlock".into())]),
        );
        assert!(answer.is_err(), "mac_login is outside the first-PIN table");
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        assert!(crate::account_gate::room_unlocked());
        assert_eq!(state()["first_pin_proof_proven"], false);
    }

    fn write_plain_client_room(room: &Room) {
        write_first_pin_client_room();
        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "DELETE FROM migration WHERE key = ?1",
                params![bir_core::legacy_claim::RECORD_KEY],
            )
            .unwrap();
    }

    fn sign_plain_client_in(room: &Room) {
        write_plain_client_room(room);
        sign_fixture_client_in();
    }

    fn assert_open_client_scope() {
        assert!(crate::account_gate::room_unlocked());
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
    }

    fn assert_client_proof_locked() {
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
        assert!(!crate::account_gate::room_unlocked());
        assert!(crate::account_gate::ensure_unlocked().is_err());
    }

    #[test]
    fn biometric_unlock_in_an_open_client_session_ends_it_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-open-client-biometric");
        write_plain_client_room(&room);
        call("set_owner_pin", pin("0817")).unwrap();
        enable_windows_biometrics(&room.id);
        sign_fixture_client_in();
        assert_open_client_scope();
        let answer = futures::executor::block_on(
            unlock_owner_biometric_with(FakeBiometricOs::windows(OwnerProofResult::Verified))
                .unwrap(),
        )
        .unwrap();
        let answer = crate::bir_module::to_json(&answer);
        assert_eq!(answer["proof"], "verified");
        assert_eq!(answer["client_ended"], true);
        assert_eq!(answer["unlocked"], false);
        assert_client_proof_locked();
    }

    #[test]
    fn device_owner_proof_in_an_open_client_session_ends_it_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-open-client-device-proof");
        sign_plain_client_in(&room);
        assert_open_client_scope();
        let proof = futures::executor::block_on(
            prove_device_owner_with(FakeBiometricOs::windows(OwnerProofResult::Verified)).unwrap(),
        )
        .unwrap();
        assert_eq!(crate::bir_module::to_json(&proof)["proof"], "verified");
        assert_client_proof_locked();
    }

    #[test]
    fn mac_login_in_an_open_client_session_ends_it_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct OsYes;
        impl crate::hooks::Hooks for OsYes {
            fn os_authenticate(&self, _reason: &str) -> bool {
                true
            }
        }
        crate::hooks::install_hooks(OsYes);
        let room = Room::open("user-open-client-mac-login");
        sign_plain_client_in(&room);
        assert_open_client_scope();
        let answer = futures::executor::block_on(
            crate::bir_module::module()
                .begin(
                    "mac_login",
                    &HostArguments::new(vec![HostValue::Str("unlock".into())]),
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(answer, HostValue::Bool(false));
        if COMPUTER_LOGIN_COMPILED {
            assert_client_proof_locked();
        } else {
            assert_open_client_scope();
        }
    }

    #[test]
    fn pin_reset_verbs_open_only_while_a_client_session_is_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-locked-client-pin-reset");
        sign_plain_client_in(&room);
        assert_open_client_scope();
        for verb in [
            "cloud_pin_reset_start",
            "cloud_pin_reset_verify",
            "cloud_pin_reset_cancel",
        ] {
            assert!(
                crate::client_scope::before(verb, &HostArguments::new(vec![])).is_err(),
                "an unlocked client session must not reach {verb}"
            );
        }
        crate::account_gate::lock_room_unlocked();
        assert!(!crate::account_gate::room_unlocked());
        for verb in [
            "cloud_pin_reset_start",
            "cloud_pin_reset_verify",
            "cloud_pin_reset_cancel",
        ] {
            assert!(
                crate::client_scope::before(verb, &HostArguments::new(vec![])).is_err(),
                "a client PIN alone is not an owner credential for {verb}"
            );
        }
        assert!(
            crate::client_scope::before("cloud_account_sign_out", &HostArguments::new(vec![]))
                .is_err(),
            "sign-out stays refused"
        );
    }

    #[test]
    fn pin_reset_verbs_open_with_a_locked_owner_credential() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-locked-owner-pin-reset");
        write_plain_client_room(&room);
        call("set_owner_pin", pin("0817")).unwrap();
        sign_fixture_client_in();
        crate::account_gate::lock_room_unlocked();
        for verb in [
            "cloud_pin_reset_start",
            "cloud_pin_reset_verify",
            "cloud_pin_reset_cancel",
        ] {
            assert!(
                crate::client_scope::before(verb, &HostArguments::new(vec![])).is_ok(),
                "the locked owner page may reach {verb}"
            );
        }
        assert!(
            crate::client_scope::before("cloud_account_sign_out", &HostArguments::new(vec![]))
                .is_err(),
            "sign-out stays refused"
        );
    }

    struct PinResetFake {
        starts: u32,
        verify_status: u16,
        verify_code: &'static str,
        unlock_during_verify: bool,
    }

    impl bir_core::cloud_account::Http for PinResetFake {
        fn exchange(
            &mut self,
            request: &bir_core::cloud_account::HttpRequest,
        ) -> Result<bir_core::cloud_account::HttpResponse, bir_core::cloud_account::CloudError>
        {
            if request.url.ends_with("/api/pin-reset/start") {
                self.starts += 1;
                return Ok(bir_core::cloud_account::HttpResponse {
                    status: 200,
                    body: format!(
                        r#"{{"request_id":"reset-request-{}","expires_in":600}}"#,
                        self.starts
                    ),
                });
            }
            if request.url.ends_with("/api/pin-reset/verify") {
                if self.unlock_during_verify {
                    assert!(
                        crate::account_gate::unlock_room(
                            crate::account_gate::room_lock_generation(),
                            crate::account_gate::UnlockSubject::Client("000123453".into()),
                        )
                        .unwrap()
                    );
                }
                if self.verify_status == 200 {
                    return Ok(bir_core::cloud_account::HttpResponse {
                        status: 200,
                        body: r#"{"verified":true,"device":"this device","at":1000}"#.into(),
                    });
                }
                return Ok(bir_core::cloud_account::HttpResponse {
                    status: self.verify_status,
                    body: format!(
                        r#"{{"error":{{"code":"{}","message":"The code is refused."}}}}"#,
                        self.verify_code
                    ),
                });
            }
            Err(bir_core::cloud_account::CloudError::Network(
                "unexpected reset path".into(),
            ))
        }
    }

    fn write_pin_reset_account(user: &str) {
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://api.buwiz.com".into(),
            access_token: "access".into(),
            refresh_token: "refresh".into(),
            access_expires_at_unix: 2_000,
            user_id: user.into(),
            email: Some("owner@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
    }

    fn locked_client_pin_reset_room(user: &str) -> Room {
        let room = Room::open(user);
        write_plain_client_room(&room);
        call("set_owner_pin", pin("0817")).unwrap();
        sign_fixture_client_in();
        assert_open_client_scope();
        crate::account_gate::lock_room_unlocked();
        assert!(!crate::account_gate::room_unlocked());
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        write_pin_reset_account(user);
        room
    }

    fn pin_reset_start(fake: &mut PinResetFake) {
        let started = crate::cloud_pin_reset::start_now(fake, None, 1_000).unwrap();
        assert_eq!(crate::bir_module::to_json(&started)["step"], "code");
    }

    #[test]
    fn pin_reset_with_a_locked_client_record_clears_it_and_permits_one_reset() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-client";
        let _room = locked_client_pin_reset_room(user);
        let generation_then = crate::account_gate::room_lock_generation();
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 200,
            verify_code: "",
            unlock_during_verify: false,
        };
        pin_reset_start(&mut fake);
        let checked = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&checked)["outcome"], "verified");
        assert!(crate::account_gate::room_lock_generation() > generation_then);
        assert_client_proof_locked();
        assert_eq!(state()["reset_proven"], true);
        assert_eq!(state()["reset_waiting"], true);
        let client = crate::bir_module::module().call(
            "sign_in_taxpayer_pin",
            &HostArguments::new(vec![
                HostValue::Str("000123453".into()),
                HostValue::Str("4321".into()),
            ]),
        );
        assert_eq!(client.unwrap(), HostValue::Bool(false));
        assert_eq!(crate::account_gate::client_scope().unwrap(), None);
        assert!(!crate::account_gate::room_unlocked());
        call("set_owner_pin", pin("2468")).unwrap();
        assert_eq!(state()["reset_proven"], false);
        assert_eq!(state()["reset_waiting"], false);
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
    }

    #[test]
    fn pin_reset_names_a_lost_connection_an_ended_sign_in_and_a_spent_code() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct NoAnswer;
        impl bir_core::cloud_account::Http for NoAnswer {
            fn exchange(
                &mut self,
                _request: &bir_core::cloud_account::HttpRequest,
            ) -> Result<bir_core::cloud_account::HttpResponse, bir_core::cloud_account::CloudError>
            {
                Err(bir_core::cloud_account::CloudError::Network(
                    "dns error".into(),
                ))
            }
        }
        let message = |answer: HostValue| crate::bir_module::to_json(&answer)["message"].clone();
        let start =
            |now| message(crate::cloud_pin_reset::start_now(&mut NoAnswer, None, now).unwrap());
        assert_eq!(
            start(1_000),
            "Your sign-in has ended. Sign out and sign in again."
        );
        write_pin_reset_account("user-pin-reset-words");
        let offline = "No connection. Check your internet and try again.";
        assert_eq!(start(1_000), offline, "the reset request itself");
        assert_eq!(
            start(5_000),
            offline,
            "the renewal of the sign-in before it"
        );
        assert_eq!(
            message(crate::cloud_pin_reset::verify_now(&mut NoAnswer, "246810", 1_000).unwrap()),
            "That reset code can no longer be used. Ask for a new one."
        );
    }

    #[test]
    fn pin_reset_without_a_client_record_still_permits_one_reset() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-no-client";
        let room = Room::open(user);
        write_plain_client_room(&room);
        call("set_owner_pin", pin("0817")).unwrap();
        crate::account_gate::lock_room_unlocked();
        write_pin_reset_account(user);
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 200,
            verify_code: "",
            unlock_during_verify: false,
        };
        pin_reset_start(&mut fake);
        let checked = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&checked)["outcome"], "verified");
        assert!(!crate::account_gate::room_unlocked());
        assert_eq!(state()["reset_proven"], true);
        call("set_owner_pin", pin("2468")).unwrap();
    }

    #[test]
    fn pin_reset_lock_before_the_new_pin_leads_back_to_the_email_code() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-lock-before-pin";
        let _room = locked_client_pin_reset_room(user);
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 200,
            verify_code: "",
            unlock_during_verify: false,
        };
        pin_reset_start(&mut fake);
        let checked = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&checked)["outcome"], "verified");
        assert_eq!(state()["reset_proven"], true);
        call("lock_now", vec![]).unwrap();
        assert_eq!(state()["reset_proven"], false);
        assert_eq!(
            call("set_owner_pin", pin("2468")).unwrap_err().message(),
            "Unlock with your current PIN first."
        );
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
        crate::account_gate::lock_room_unlocked();
        pin_reset_start(&mut fake);
        assert_eq!(
            fake.starts, 2,
            "the lock ended the proof, so start asks again"
        );
    }

    #[test]
    fn pin_reset_proof_does_not_survive_a_process_restart() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-restart-before-pin";
        let _room = locked_client_pin_reset_room(user);
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 200,
            verify_code: "",
            unlock_during_verify: false,
        };
        pin_reset_start(&mut fake);
        let checked = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&checked)["outcome"], "verified");
        assert_eq!(state()["reset_proven"], true);
        *ACCOUNT_SIGN_IN_PROOF
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        assert_eq!(state()["reset_proven"], false);
        assert_eq!(
            call("set_owner_pin", pin("2468")).unwrap_err().message(),
            "Unlock with your current PIN first."
        );
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
    }

    #[test]
    fn pin_reset_wrong_and_expired_codes_change_nothing_with_a_client_record() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-client-wrong";
        let _room = locked_client_pin_reset_room(user);
        let generation_then = crate::account_gate::room_lock_generation();
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 400,
            verify_code: "invalid_code",
            unlock_during_verify: false,
        };
        pin_reset_start(&mut fake);
        let wrong = crate::cloud_pin_reset::verify_now(&mut fake, "000000", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&wrong)["outcome"], "wrong");
        fake.verify_code = "code_expired";
        let expired = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_020).unwrap();
        assert_eq!(crate::bir_module::to_json(&expired)["outcome"], "expired");
        assert_eq!(crate::account_gate::room_lock_generation(), generation_then);
        assert!(!crate::account_gate::room_unlocked());
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        assert_eq!(state()["reset_proven"], false);
    }

    #[test]
    fn pin_reset_verify_outruns_a_client_unlock_in_flight() {
        if crate::test_isolation::isolate() {
            return;
        }
        let user = "user-pin-reset-client-race";
        let _room = locked_client_pin_reset_room(user);
        let generation_then = crate::account_gate::room_lock_generation();
        let mut fake = PinResetFake {
            starts: 0,
            verify_status: 200,
            verify_code: "",
            unlock_during_verify: true,
        };
        pin_reset_start(&mut fake);
        let checked = crate::cloud_pin_reset::verify_now(&mut fake, "246810", 1_010).unwrap();
        assert_eq!(crate::bir_module::to_json(&checked)["outcome"], "verified");
        assert!(crate::account_gate::room_lock_generation() > generation_then);
        assert_client_proof_locked();
        assert_eq!(state()["reset_proven"], true);
        call("set_owner_pin", pin("2468")).unwrap();
    }

    #[test]
    fn first_pin_unoffered_mac_login_is_refused_before_the_os_prompt() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct OsYes;
        impl crate::hooks::Hooks for OsYes {
            fn os_authenticate(&self, _reason: &str) -> bool {
                true
            }
        }
        crate::hooks::install_hooks(OsYes);

        let room = Room::open("user-first-pin-client-mac-unoffered");
        sign_first_pin_client_in(&room);
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::ComputerLogin);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(state()["device_proof"], false);
        crate::account_gate::lock_room_unlocked();
        let answer = crate::bir_module::module().begin(
            "mac_login",
            &HostArguments::new(vec![HostValue::Str("unlock".into())]),
        );
        assert!(answer.is_err(), "mac_login is outside the first-PIN table");
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        assert!(!crate::account_gate::room_unlocked());
        assert!(crate::account_gate::ensure_unlocked().is_err());
        assert_eq!(state()["first_pin_proof_proven"], false);
    }

    #[test]
    fn first_pin_device_owner_proof_in_a_client_session_ends_it_locked_before_recording() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-device-proof");
        sign_first_pin_client_in(&room);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(state()["device_proof"], DEVICE_PROOF_PLATFORM);
        let proof = futures::executor::block_on(
            prove_device_owner_with(FakeBiometricOs::windows(OwnerProofResult::Verified)).unwrap(),
        )
        .unwrap();
        assert_eq!(crate::bir_module::to_json(&proof)["proof"], "verified");
        assert_first_pin_client_locked();
        assert_eq!(state()["first_pin_proof_proven"], DEVICE_PROOF_PLATFORM);
    }

    #[test]
    fn first_pin_legacy_pin_adoption_also_needs_the_fresh_proof() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-adoption-guard");
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "helpdesk")
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting("app_lock_pin_hash", &bir_core::crypto::hash_pin("0817"))
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert!(
            call("verify_owner_pin", pin("0817"))
                .unwrap_err()
                .message()
                .contains("Prove this older data is yours")
        );
        let bir = crate::bir_module::module();
        assert_eq!(
            bir.call(
                "use_recovery_key",
                &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
            )
            .unwrap(),
            HostValue::Bool(true)
        );
        assert_eq!(
            call("verify_owner_pin", pin("0817")).unwrap(),
            HostValue::Bool(true)
        );
    }
    fn first_pin_current_code(secret: &str) -> String {
        use totp_rs::{Algorithm, Secret, TOTP};
        let bytes = Secret::Encoded(secret.to_string()).to_bytes().unwrap();
        TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, None, String::new())
            .unwrap()
            .generate_current()
            .unwrap()
    }

    const FIRST_PIN_TOTP_SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

    fn write_first_pin_helpdesk(room: &Room) {
        write_first_pin_claim(room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("access_mode", "helpdesk")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
    }

    fn write_first_pin_entry_room(room: &Room, solo: bool) {
        write_first_pin_claim(room, bir_core::legacy_claim::UnlockedBy::RecoveryKey);
        crate::bir_module::with_lock_database(|db| {
            for (root, name) in [
                ("000111225", "Owner Example Corp"),
                ("000123453", "Client Example Corp"),
            ] {
                db.create_taxpayer(bir_core::tax_profile::NewTaxpayer {
                    tin_root: root.into(),
                    name: name.into(),
                    taxpayer_type: bir_core::profile::TaxpayerType::Corporation,
                    birth_date: None,
                    head_office: bir_core::tax_profile::BranchFacts {
                        rdo_code: "043".into(),
                        registered_address: "2 Sample Road, Makati".into(),
                        zip_code: "1200".into(),
                        phone: "0280000001".into(),
                        email: "books@example.com".into(),
                    },
                })
                .map_err(|error| HostError::new(error.to_string()))?;
            }
            db.set_taxpayer_pin_hash("000123453", Some(&bir_core::crypto::hash_pin("4321")))
                .map_err(|error| HostError::new(error.to_string()))?;
            db.set_taxpayer_totp_secret("000123453", Some(FIRST_PIN_TOTP_SECRET))
                .map_err(|error| HostError::new(error.to_string()))?;
            if solo {
                db.set_setting("admin_tin_root", "000111225")
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_setting("access_mode", "solo")
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_taxpayer_pin_hash("000111225", Some(&bir_core::crypto::hash_pin("0817")))
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_taxpayer_totp_secret("000111225", Some(FIRST_PIN_TOTP_SECRET))
                    .map_err(|error| HostError::new(error.to_string()))?;
            } else {
                db.set_setting("access_mode", "helpdesk")
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_setting("app_lock_pin_hash", &bir_core::crypto::hash_pin("0817"))
                    .map_err(|error| HostError::new(error.to_string()))?;
                db.set_setting("app_totp_secret", FIRST_PIN_TOTP_SECRET)
                    .map_err(|error| HostError::new(error.to_string()))?;
            }
            Ok(())
        })
        .unwrap();
    }

    fn first_pin_entry_attempts(room_name: &str, solo: bool, claiming: bool) {
        let room = Room::open(room_name);
        write_first_pin_entry_room(&room, solo);
        assert_eq!(state()["first_pin_proof_required"], true);
        if claiming {
            assert!(
                crate::account_gate::unlock_room(
                    crate::account_gate::room_lock_generation(),
                    crate::account_gate::UnlockSubject::Owner,
                )
                .unwrap()
            );
        }
        assert_eq!(crate::account_gate::room_unlocked(), claiming);
        let bir = crate::bir_module::module();
        let code = first_pin_current_code(FIRST_PIN_TOTP_SECRET);
        let cases = [
            (
                "verify_taxpayer_pin",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("4321".into()),
                ],
            ),
            (
                "verify_taxpayer_totp",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str(code.clone()),
                ],
            ),
            (
                "sign_in_taxpayer_pin",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("4321".into()),
                ],
            ),
            (
                "sign_in_taxpayer_totp",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str(code.clone()),
                ],
            ),
            (
                "open_taxpayer_with_admin_pin",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("0817".into()),
                ],
            ),
            (
                "open_taxpayer_with_admin_totp",
                vec![HostValue::Str("000123453".into()), HostValue::Str(code)],
            ),
        ];
        for _round in 0..6 {
            for (verb, arguments) in &cases {
                assert_eq!(
                    bir.call(verb, &HostArguments::new(arguments.clone()))
                        .unwrap(),
                    HostValue::Bool(false),
                    "{verb} opened the proof-required room"
                );
                assert_eq!(crate::account_gate::client_scope().unwrap(), None);
                assert_eq!(crate::account_gate::room_unlocked(), claiming);
            }
        }
        let store = bir_core::rooms::device_store_here();
        let client_key = bir_core::owner_lock::AttemptKey::client(Some(&room.id), "000123453");
        let admin_key = bir_core::owner_lock::AttemptKey::admin(Some(&room.id));
        assert_eq!(
            store
                .with(false, |store| store.attempts(&client_key))
                .unwrap()
                .unwrap(),
            bir_core::owner_lock::AttemptRow::default()
        );
        assert_eq!(
            store
                .with(false, |store| store.attempts(&admin_key))
                .unwrap()
                .unwrap(),
            bir_core::owner_lock::AttemptRow::default()
        );
    }

    #[test]
    fn first_pin_refuses_every_registered_verb_outside_the_allow_list() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-registration-table");
        write_first_pin_entry_room(&room, false);
        assert_eq!(state()["first_pin_proof_required"], true);
        let module = crate::bir_module::module();
        for name in module.function_names() {
            let answer = crate::client_scope::before(&name, &HostArguments::new(vec![]));
            if !crate::client_scope::first_pin_allows(&name) {
                assert!(
                    answer.is_err(),
                    "{name} acted outside the first-PIN allow-list"
                );
            }
        }
        assert!(
            crate::client_scope::before("owner_lock_state", &HostArguments::new(vec![])).is_ok()
        );
    }

    #[test]
    fn first_pin_room_verbs_stay_refused_after_a_proof_until_the_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-after-proof-table");
        write_first_pin_entry_room(&room, false);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
            )
            .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "use_recovery_key",
                    &HostArguments::new(vec![HostValue::Str("AAAA-BBBB-CCCC-DDDD".into())]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
        assert_eq!(state()["first_pin_proof_proven"], true);
        let rotated =
            crate::bir_module::module().call("create_recovery_key", &HostArguments::new(vec![]));
        assert_eq!(
            rotated.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(false)
        );
    }

    #[test]
    fn first_pin_client_credentials_do_not_open_a_helpdesk_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_entry_attempts("user-first-pin-client-entry-helpdesk", false, false);
    }

    #[test]
    fn first_pin_client_credentials_do_not_open_a_solo_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_entry_attempts("user-first-pin-client-entry-solo", true, false);
    }

    #[test]
    fn first_pin_client_credentials_do_not_open_a_claiming_helpdesk_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_entry_attempts("user-first-pin-client-claiming-helpdesk", false, true);
    }

    #[test]
    fn first_pin_client_credentials_do_not_open_a_claiming_solo_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_entry_attempts("user-first-pin-client-claiming-solo", true, true);
    }

    #[test]
    fn first_pin_client_sign_in_returns_after_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-after-owner-pin");
        write_first_pin_entry_room(&room, false);
        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "UPDATE owner_lock SET pin_phc = ?1 WHERE room_id = ?2",
                params![bir_core::crypto::hash_pin("0817"), room.id.as_str()],
            )
            .unwrap();
        assert_eq!(state()["first_pin_proof_required"], false);
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
    }

    #[test]
    fn typed_pin_and_never_proof_rooms_keep_client_sign_in() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-typed-pin-claim");
        write_first_pin_entry_room(&room, false);
        write_first_pin_claim(&room, bir_core::legacy_claim::UnlockedBy::Pin);
        assert_eq!(state()["first_pin_proof_required"], false);
        assert_eq!(
            crate::bir_module::module()
                .call(
                    "sign_in_taxpayer_pin",
                    &HostArguments::new(vec![
                        HostValue::Str("000123453".into()),
                        HostValue::Str("4321".into()),
                    ]),
                )
                .unwrap(),
            HostValue::Bool(true)
        );
    }

    #[test]
    fn first_pin_admin_pin_does_not_open_a_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-admin-pin");
        sign_first_pin_client_in(&room);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("app_lock_pin_hash", &bir_core::crypto::hash_pin("0817"))
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        crate::account_gate::lock_room_unlocked();
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        let answer = crate::bir_module::module()
            .call(
                "verify_admin_pin",
                &HostArguments::new(vec![HostValue::Str("0817".into())]),
            )
            .unwrap();
        assert_eq!(answer, HostValue::Bool(false));
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        assert!(!crate::account_gate::room_unlocked());
        assert!(crate::account_gate::ensure_unlocked().is_err());
    }

    #[test]
    fn first_pin_admin_totp_does_not_open_a_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-admin-totp");
        sign_first_pin_client_in(&room);
        crate::bir_module::with_lock_database(|db| {
            db.set_setting("app_totp_secret", FIRST_PIN_TOTP_SECRET)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        crate::account_gate::lock_room_unlocked();
        assert_eq!(state()["first_pin_proof_required"], true);
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        let answer = crate::bir_module::module()
            .call(
                "verify_admin_totp",
                &HostArguments::new(vec![HostValue::Str(
                    first_pin_current_code(FIRST_PIN_TOTP_SECRET).into(),
                )]),
            )
            .unwrap();
        assert_eq!(answer, HostValue::Bool(false));
        assert_eq!(
            crate::account_gate::client_scope().unwrap().as_deref(),
            Some("000123453")
        );
        assert!(!crate::account_gate::room_unlocked());
        assert!(crate::account_gate::ensure_unlocked().is_err());
    }

    fn first_pin_client_write_is_refused(room_name: &str, verb: &str, arguments: Vec<HostValue>) {
        let room = Room::open(room_name);
        write_first_pin_entry_room(&room, false);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert!(
            crate::account_gate::unlock_room(
                crate::account_gate::room_lock_generation(),
                crate::account_gate::UnlockSubject::Owner,
            )
            .unwrap()
        );
        let before = crate::bir_module::with_lock_database(|db| {
            db.taxpayer_credentials("000123453")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        let result = crate::bir_module::module().call(verb, &HostArguments::new(arguments));
        assert_eq!(
            result.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        let after = crate::bir_module::with_lock_database(|db| {
            db.taxpayer_credentials("000123453")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(after.pin_hash, before.pin_hash);
        assert_eq!(after.totp_secret, before.totp_secret);
    }

    #[test]
    fn first_pin_taxpayer_pin_is_not_written_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_client_write_is_refused(
            "user-first-pin-set-taxpayer-pin",
            "set_taxpayer_pin",
            vec![
                HostValue::Str("000123453".into()),
                HostValue::Str("9999".into()),
            ],
        );
    }

    #[test]
    fn first_pin_profile_pin_is_not_written_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        first_pin_client_write_is_refused(
            "user-first-pin-set-profile-pin",
            "set_profile_pin",
            vec![
                HostValue::Str("00012345300000".into()),
                HostValue::Str("9999".into()),
            ],
        );
    }

    #[test]
    fn first_pin_taxpayer_totp_is_not_written_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXQ";
        first_pin_client_write_is_refused(
            "user-first-pin-set-taxpayer-totp",
            "set_taxpayer_totp",
            vec![
                HostValue::Str("000123453".into()),
                HostValue::Str(secret.into()),
                HostValue::Str(first_pin_current_code(secret).into()),
            ],
        );
    }

    #[test]
    fn first_pin_profile_totp_is_not_written_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXQ";
        first_pin_client_write_is_refused(
            "user-first-pin-set-profile-totp",
            "set_profile_totp",
            vec![
                HostValue::Str("00012345300000".into()),
                HostValue::Str(secret.into()),
                HostValue::Str(first_pin_current_code(secret).into()),
            ],
        );
    }

    #[test]
    fn first_pin_client_writes_return_after_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-client-writes-after-owner-pin");
        write_first_pin_entry_room(&room, false);
        rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
            .unwrap()
            .execute(
                "UPDATE owner_lock SET pin_phc = ?1 WHERE room_id = ?2",
                params![bir_core::crypto::hash_pin("0817"), room.id.as_str()],
            )
            .unwrap();
        assert_eq!(state()["first_pin_proof_required"], false);
        assert!(
            crate::account_gate::unlock_room(
                crate::account_gate::room_lock_generation(),
                crate::account_gate::UnlockSubject::Owner,
            )
            .unwrap()
        );
        let secret = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXQ";
        let code = first_pin_current_code(secret);
        for (verb, arguments) in [
            (
                "set_taxpayer_pin",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("9999".into()),
                ],
            ),
            (
                "set_profile_pin",
                vec![
                    HostValue::Str("00012345300000".into()),
                    HostValue::Str("9999".into()),
                ],
            ),
            (
                "set_taxpayer_totp",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str(secret.into()),
                    HostValue::Str(code.clone().into()),
                ],
            ),
            (
                "set_profile_totp",
                vec![
                    HostValue::Str("00012345300000".into()),
                    HostValue::Str(secret.into()),
                    HostValue::Str(code.clone().into()),
                ],
            ),
        ] {
            assert_eq!(
                crate::bir_module::module()
                    .call(verb, &HostArguments::new(arguments))
                    .unwrap(),
                HostValue::Null,
                "{verb} stayed closed after the owner PIN existed"
            );
        }
    }

    fn first_pin_setup_room(room_name: &str, owner_pin: bool) -> Room {
        let room = Room::open(room_name);
        write_first_pin_entry_room(&room, true);
        if owner_pin {
            rusqlite::Connection::open(Layout::at(room._folder.path()).device_db())
                .unwrap()
                .execute(
                    "UPDATE owner_lock SET pin_phc = ?1 WHERE room_id = ?2",
                    params![bir_core::crypto::hash_pin("0817"), room.id.as_str()],
                )
                .unwrap();
        }
        assert!(
            crate::account_gate::unlock_room(
                crate::account_gate::room_lock_generation(),
                crate::account_gate::UnlockSubject::Owner,
            )
            .unwrap()
        );
        room
    }

    fn setup_change_call(verb: &str, arguments: Vec<HostValue>) -> Result<HostValue, HostError> {
        crate::bir_module::module().call(verb, &HostArguments::new(arguments))
    }

    #[test]
    fn first_pin_change_owner_is_refused_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = first_pin_setup_room("user-first-pin-change-owner", false);
        let result = setup_change_call(
            "change_owner",
            vec![
                HostValue::Str("000123453".into()),
                HostValue::Str("0817".into()),
                HostValue::Null,
            ],
        );
        assert_eq!(
            result.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        let admin_root = crate::bir_module::with_lock_database(|db| {
            db.get_setting("admin_tin_root")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(admin_root.as_deref(), Some("000111225"));
    }

    #[test]
    fn first_pin_change_to_helpdesk_is_refused_in_a_claiming_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = first_pin_setup_room("user-first-pin-change-helpdesk", false);
        let result = setup_change_call(
            "change_to_helpdesk",
            vec![
                HostValue::Str("0817".into()),
                HostValue::Null,
                HostValue::Str("9999".into()),
            ],
        );
        assert_eq!(
            result.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        let mode = crate::bir_module::with_lock_database(|db| {
            db.get_setting("access_mode")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(mode.as_deref(), Some("solo"));
    }

    #[test]
    fn first_pin_change_owner_returns_after_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = first_pin_setup_room("user-first-pin-change-owner-open", true);
        assert!(
            setup_change_call(
                "change_owner",
                vec![
                    HostValue::Str("000123453".into()),
                    HostValue::Str("0817".into()),
                    HostValue::Null,
                ],
            )
            .is_ok()
        );
    }

    #[test]
    fn first_pin_change_to_helpdesk_returns_after_the_owner_pin_exists() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _room = first_pin_setup_room("user-first-pin-change-helpdesk-open", true);
        assert!(
            setup_change_call(
                "change_to_helpdesk",
                vec![
                    HostValue::Str("0817".into()),
                    HostValue::Null,
                    HostValue::Str("9999".into()),
                ],
            )
            .is_ok()
        );
    }

    #[test]
    fn first_pin_admin_pin_is_not_written_in_a_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-set-admin-pin");
        write_first_pin_helpdesk(&room);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert!(
            crate::account_gate::unlock_room(
                crate::account_gate::room_lock_generation(),
                crate::account_gate::UnlockSubject::Owner,
            )
            .unwrap()
        );
        let result = crate::bir_module::module().call(
            "set_admin_pin",
            &HostArguments::new(vec![HostValue::Str("0817".into())]),
        );
        assert_eq!(
            result.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        let written = crate::bir_module::with_lock_database(|db| {
            db.get_setting("app_lock_pin_hash")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(written, None);
    }

    #[test]
    fn first_pin_admin_totp_is_not_written_in_a_proof_required_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        let room = Room::open("user-first-pin-set-admin-totp");
        write_first_pin_helpdesk(&room);
        assert_eq!(state()["first_pin_proof_required"], true);
        assert!(
            crate::account_gate::unlock_room(
                crate::account_gate::room_lock_generation(),
                crate::account_gate::UnlockSubject::Owner,
            )
            .unwrap()
        );
        let result = crate::bir_module::module().call(
            "set_admin_totp",
            &HostArguments::new(vec![
                HostValue::Str(FIRST_PIN_TOTP_SECRET.into()),
                HostValue::Str(first_pin_current_code(FIRST_PIN_TOTP_SECRET).into()),
            ]),
        );
        assert_eq!(
            result.unwrap_err().message(),
            "Set the owner PIN for this device first."
        );
        let written = crate::bir_module::with_lock_database(|db| {
            db.get_setting("app_totp_secret")
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        assert_eq!(written, None);
    }
}
