//! A3a: the migration verbs the page calls (PLAN §A.4). The machine in [`crate::session`] owns
//! the room, the claim and the migration state — what lives here is only the TSX-facing surface:
//! the state read, Try again, the offer's answer, the sign-out confirm's count and the Settings
//! safety-copy row, each reading the machine's snapshot or driving its verbs.

use bir_core::legacy_claim::LegacyClaim;
use bir_core::rooms::Layout;

use gpui_shell::host_modules::HostFuture;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};

pub const DECLARATIONS: &str = r#"
/** The migration state the sign-in flow shows a page for after session_opened. */
export function migration_state(): {
    kind: "none" | "opening" | "moving" | "transient" | "permanent" | "moved_not_opened" | "offered" | "device_store" | "legacy_unlock";
    copy_saved: boolean;
    detail: string;
};
/** The transient page's Try again: the claim and the room open run again for the saved sign-in. */
export function migration_try_again(): void;
/** "Look again for the first app's data" (the palette action): clears a recorded keychain refusal and
 *  retries the staging with the person present (the store may prompt, bounded), then re-runs the account
 *  open so a staged database is claimed or offered. kind: staged (the first app's data was decrypted
 *  now), present (a legacy file already waits there — nothing of the first app's was staged), none
 *  (nothing to stage), refused (the key read failed again), error. opened says the account open was
 *  asked again because evidence waits at the legacy path. */
export function legacy_first_app_retry(): Promise<{ kind: "staged" | "present" | "none" | "refused" | "busy" | "error"; detail: string; opened: boolean }>;
/** The offer page's answer: `no` marks the file not this account's; `not_now` leaves it for the
 *  next launch; `add` imports the offered profiles into this account's room and sets the file aside. */
export function migration_offer_answer(answer: string): { restored: number; kept: number; skipped: number };

/** The locked older-data page's offered credential kinds; computer_login says the once-per-claim OS fallback is unused. */
export function legacy_unlock_state(): { offered: boolean; pin: boolean; authenticator: boolean; recovery_key: boolean; computer_login: boolean };
/** Try one old credential (`pin`, `authenticator`, `recovery_key`, `computer_login`). A match imports the data into this room. */
export function legacy_unlock_try(kind: string, secret: string): Promise<{ kind: "ok" | "wrong" | "wait" | "unavailable"; wait_secs: number; profiles: number; restored: number; kept: number; skipped: number }>;
/** Not mine: leave the older file exactly where it is, keep this account's empty room and do not offer it to this account again. */
export function legacy_unlock_not_mine(): void;
/** Not now: leave the older file exactly where it is and answer nothing — the page is dismissed for
 *  this open and comes back on a later one, because nothing is written and the note is recomputed at every open. */
export function legacy_unlock_not_now(): void;
/** How many returns of the open room are Queued or sending now — the sign-out confirm's count, no names. */
export function returns_waiting_count(): number;
/** The pre-rooms safety copy of the open room's claim, for Settings › Import / Export: kept-until
 *  date (unix), or the reason it is kept, or none when there is no copy. */
export function safety_copy_status(): { kind: "none" } | { kind: "until"; stamp: number } | { kind: "kept"; reason: string };
"#;

/// Register the migration verbs (the moving and failure pages, the offer, the sign-out count, the
/// Settings safety-copy row).
pub fn register(module: HostModule) -> HostModule {
    module
        .function("migration_state", |_| migration_state_value())
        .function("migration_try_again", |_| migration_try_again())
        .function("migration_offer_answer", migration_offer_answer)
        .async_function("legacy_first_app_retry", legacy_first_app_retry)
        .function("legacy_unlock_state", |_| legacy_unlock_state())
        .async_function("legacy_unlock_try", legacy_unlock_try)
        .function("legacy_unlock_not_mine", |_| legacy_unlock_not_mine())
        .function("legacy_unlock_not_now", |_| legacy_unlock_not_now())
        .function("returns_waiting_count", |_| returns_waiting_count())
        .function("safety_copy_status", |_| safety_copy_status())
}

fn migration_state_value() -> HostResult {
    // §1: the state is computed from the phase — never a state of its own. The offer's binding
    // needs no comparison here: the note IS in the phase, so a close or a replace ends it (X2
    // by construction). DeviceStore is §7's store-error page.
    let (kind, copy_saved, detail) = match crate::session::migration_state() {
        None => ("none", false, String::new()),
        Some(crate::session::MigrationState::Moving) => ("moving", false, String::new()),
        Some(crate::session::MigrationState::Opening) => ("opening", false, String::new()),
        Some(crate::session::MigrationState::Transient { copy_saved, detail }) => {
            ("transient", copy_saved, detail)
        }
        Some(crate::session::MigrationState::Permanent { detail }) => ("permanent", false, detail),
        Some(crate::session::MigrationState::MovedNotOpened { detail }) => {
            ("moved_not_opened", false, detail)
        }
        Some(crate::session::MigrationState::DeviceStore { detail }) => {
            ("device_store", false, detail)
        }
        Some(crate::session::MigrationState::Offered) => ("offered", false, String::new()),
        Some(crate::session::MigrationState::LegacyUnlock) => {
            ("legacy_unlock", false, String::new())
        }
    };
    Ok(HostObject::new()
        .field("kind", kind)
        .field("copy_saved", copy_saved)
        .field("detail", detail)
        .into())
}

/// The palette action's retry of the first app's staging (§sqlcipher_import): a keychain refusal or
/// failure is recorded and never re-asked at an account open, so only this person action asks again.
/// The key read here is bounded too (long enough to answer the store's prompt) — and that is exactly
/// why this verb is ASYNC: a sync host call blocks the engine (window repaint, input), and a keychain
/// prompt can wait a minute. The open is re-run only when something is staged, and the answer says
/// what happened for the toast.
fn legacy_first_app_retry(arguments: &HostArguments) -> Result<HostFuture, HostError> {
    let _ = arguments;
    let device_override = bir_core::platform::capture_device_dir_override();
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    std::thread::Builder::new()
        .name("legacy-first-app-retry".into())
        .spawn(move || {
            let answer = device_override.run(legacy_first_app_retry_work);
            let _ = sender.send(answer);
        })
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(Box::pin(async move {
        receiver.await.unwrap_or_else(|_| {
            Err(HostError::new(
                "the first-app retry ended without an answer",
            ))
        })
    }))
}

fn legacy_first_app_retry_work() -> HostResult {
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("first-app retry refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before looking for the first app's data",
        ));
    }
    // Owner-only, as Try again is: a client session must never disturb or replace the owner's room.
    let snapshot = crate::session::snapshot();
    let blocked_without_room = matches!(snapshot.phase_kind, crate::session::PhaseKind::Blocked)
        && snapshot.room.is_none();
    if !blocked_without_room && crate::account_gate::client_scope()?.is_some() {
        return Err(HostError::new(crate::client_scope::CLIENT_WRITE_REFUSED));
    }
    // A practice account never picks up real local data — the same gate the automatic staging at
    // an account open applies. Here the person asked, so the answer says why nothing happens.
    let stored = bir_core::cloud_account::load_stored_account()
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new("no one is signed in"))?;
    if stored.practice {
        tracing::info!("first-app retry skipped for a practice account");
        return Ok(HostObject::new()
            .field("kind", "refused")
            .field(
                "detail",
                "a practice account never picks up the first app's data",
            )
            .field("opened", false)
            .into());
    }
    // While the owner's claim thread is alive it is itself on its way through this same evidence:
    // a second claim would tear its open down underneath it. The staging is not even run — the live
    // claim runs its own — and the person is asked to try again in a moment.
    if crate::session::opening_claim_alive() {
        return Ok(HostObject::new()
            .field("kind", "busy")
            .field(
                "detail",
                "the account is opening; look again when it is open",
            )
            .field("opened", false)
            .into());
    }
    let staged = match bir_core::sqlcipher_import::retry_here() {
        Ok(staged) => staged,
        Err(error) => {
            return Ok(HostObject::new()
                .field("kind", "refused")
                .field("detail", error.to_string())
                .field("opened", false)
                .into());
        }
    };
    use bir_core::sqlcipher_import::Staged;
    let restage = matches!(
        staged,
        Staged::Staged { .. } | Staged::AlreadyStaged | Staged::LegacyPresent
    );
    let mut opened = false;
    if restage {
        let owner = crate::session::Owner::of_stored(&stored)
            .ok_or_else(|| HostError::new("the sign-in is not a room owner's"))?;
        // New evidence on disk forces the claim to run again even while this owner's room is
        // already open — the staged data must reach its offer now, not after a relaunch. With
        // nothing at the legacy path (already claimed and set aside) a Try again stays the
        // no-op the open session expects, and the toast must not claim anything is opening.
        let evidence = Layout::here().legacy_database().exists();
        opened = evidence;
        crate::session::begin_open(
            owner,
            crate::bir_module::this_engine(),
            if evidence {
                crate::session::OpenWhy::LookAgain
            } else {
                crate::session::OpenWhy::TryAgain
            },
        );
    }
    let (kind, detail) = match staged {
        Staged::Staged { .. } => (
            "staged",
            "the first app's data was found and decrypted".to_owned(),
        ),
        Staged::AlreadyStaged => ("staged", "the first app's data is already there".to_owned()),
        Staged::LegacyPresent => (
            "present",
            "a legacy file is already there; nothing of the first app's was staged".to_owned(),
        ),
        Staged::KeyRefused => (
            "refused",
            "the key could not be read; nothing was decrypted".to_owned(),
        ),
        Staged::Nothing => ("none", "no data of the first app was found".to_owned()),
    };
    Ok(HostObject::new()
        .field("kind", kind)
        .field("detail", detail)
        .field("opened", opened)
        .into())
}

/// The transient page's Try again: the open begins again for the saved sign-in (§3). The page
/// re-reads migration_state after it.
fn migration_try_again() -> HostResult {
    // The one older-data gate: even retrying the migration machinery waits for the owner proof.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data retry refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    // Try again exists for the Blocked page, where no room is open. Everywhere else it is
    // owner-only: a client session must never use it to disturb or replace the owner's room.
    let snapshot = crate::session::snapshot();
    let blocked_without_room = matches!(snapshot.phase_kind, crate::session::PhaseKind::Blocked)
        && snapshot.room.is_none();
    if !blocked_without_room && crate::account_gate::client_scope()?.is_some() {
        return Err(HostError::new(crate::client_scope::CLIENT_WRITE_REFUSED));
    }
    let stored = bir_core::cloud_account::load_stored_account()
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new("no one is signed in"))?;
    let owner = crate::session::Owner::of_stored(&stored)
        .ok_or_else(|| HostError::new("the sign-in is not a room owner's"))?;
    crate::session::begin_open(
        owner,
        crate::bir_module::this_engine(),
        crate::session::OpenWhy::TryAgain,
    );
    Ok(HostValue::Null)
}

/// §A.3.6: the offer's answer. Add is out of reach in this version; Not now leaves the file
/// where it is, and No marks it not this account's without opening or moving it.
fn claim_read_error(error: bir_core::rooms::DeviceStoreError) -> HostError {
    tracing::warn!("migration offer record not read: {error}");
    HostError::new("the migration offer cannot be read")
}

fn offer_answer_error(error: bir_core::rooms::DeviceStoreError) -> HostError {
    tracing::warn!("migration offer answer not saved: {error}");
    HostError::new("the offer answer cannot be saved")
}

fn claimant_now() -> Result<bir_core::legacy_claim::Claimant, HostError> {
    let stored = bir_core::cloud_account::load_stored_account()
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new("no one is signed in"))?;
    Ok(bir_core::legacy_claim::Claimant {
        server_url: stored.server_url.clone(),
        user_id: stored.user_id.clone(),
        email: stored.email.clone(),
        practice: stored.practice,
    })
}

fn legacy_claim_now() -> Result<LegacyClaim, HostError> {
    LegacyClaim::here().map_err(claim_read_error)
}

/// The locked offer on disk now. Reconstructed at every answer: nothing stale is ever unlocked or moved.
fn locked_offer_now(
    claim: &LegacyClaim,
    claimant: &bir_core::legacy_claim::Claimant,
) -> Result<bir_core::legacy_claim::LockedOffer, HostError> {
    match claim.start(claimant) {
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(offer)) => {
            Ok(offer)
        }
        _ => Err(HostError::new(
            "the locked older data offer is not open now",
        )),
    }
}

fn legacy_unlock_state() -> HostResult {
    // start() is not a pure read: it can finish or close an interrupted claim. The state read
    // therefore waits behind the same owner proof as the credential verbs it feeds.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data state refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    let claimant = claimant_now()?;
    let claim = legacy_claim_now()?;
    let (pin, authenticator, recovery_key) = match claim.start(&claimant) {
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(offer)) => {
            let kinds = offer.kinds();
            (kinds.pin, kinds.authenticator, kinds.recovery_key)
        }
        bir_core::legacy_claim::Start::Locked(locked) => {
            let kinds = locked.kinds();
            (kinds.pin, kinds.authenticator, kinds.recovery_key)
        }
        _ => (false, false, false),
    };
    let offered = pin || authenticator || recovery_key;
    let os_can_check = cfg!(windows) || cfg!(target_os = "macos") || cfg!(target_os = "ios");
    let computer_login = offered && os_can_check && !claim.os_login_used().unwrap_or(true);
    Ok(HostObject::new()
        .field("offered", offered)
        .field("pin", pin)
        .field("authenticator", authenticator)
        .field("recovery_key", recovery_key)
        .field("computer_login", computer_login)
        .into())
}

fn refusal_fields(reason: bir_core::legacy_claim::RefusedReason) -> HostObject {
    match reason {
        bir_core::legacy_claim::RefusedReason::Wrong { wait_started } => HostObject::new()
            .field("kind", "wrong")
            .field(
                "wait_secs",
                wait_started.map(|wait| wait.as_secs()).unwrap_or(0),
            )
            .field("profiles", 0)
            .field("restored", 0)
            .field("kept", 0)
            .field("skipped", 0),
        bir_core::legacy_claim::RefusedReason::Waiting(wait) => HostObject::new()
            .field("kind", "wait")
            .field("wait_secs", wait.as_secs())
            .field("profiles", 0)
            .field("restored", 0)
            .field("kept", 0)
            .field("skipped", 0),
        bir_core::legacy_claim::RefusedReason::Unanswered(_) => HostObject::new()
            .field("kind", "unavailable")
            .field("wait_secs", 0)
            .field("profiles", 0)
            .field("restored", 0)
            .field("kept", 0)
            .field("skipped", 0),
    }
}

fn legacy_unlock_try(arguments: &HostArguments) -> Result<HostFuture, HostError> {
    let kind = arguments.string(0)?.to_owned();
    let secret = arguments.string(1)?.to_owned();
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    let device_override = bir_core::platform::capture_device_dir_override();
    std::thread::Builder::new()
        .name("legacy-os-proof".into())
        .spawn(move || {
            let answer = device_override.run(|| legacy_unlock_try_work(&kind, &secret));
            let _ = sender.send(answer);
        })
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(Box::pin(async move {
        receiver
            .await
            .unwrap_or_else(|_| Err(HostError::new("the legacy unlock ended without an answer")))
    }))
}

fn claim_outcome_result(outcome: bir_core::legacy_claim::Outcome) -> HostResult {
    match outcome {
        bir_core::legacy_claim::Outcome::Done {
            restored,
            kept,
            skipped,
            ..
        } => Ok(HostObject::new()
            .field("kind", "ok")
            .field("wait_secs", 0)
            .field("profiles", 0)
            .field("restored", restored)
            .field("kept", kept)
            .field("skipped", skipped)
            .into()),
        bir_core::legacy_claim::Outcome::MovedNotOpened(failure) => {
            Err(HostError::new(failure.detail))
        }
        bir_core::legacy_claim::Outcome::Transient(failure) => Err(HostError::new(failure.detail)),
        bir_core::legacy_claim::Outcome::Permanent(failure) => Err(HostError::new(failure.detail)),
    }
}

fn unlock_after_legacy_success(locks_then: u64, epoch_then: u64) {
    if crate::session::snapshot().epoch != epoch_then {
        tracing::warn!(
            "legacy unlock finished after the session moved on; its owner unlock was not bound"
        );
        return;
    }
    match crate::account_gate::unlock_room(locks_then, crate::account_gate::UnlockSubject::Owner) {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!("legacy unlock moved the room but its owner unlock did not bind")
        }
        Err(error) => {
            tracing::warn!("legacy unlock moved the room but its owner unlock failed: {error}")
        }
    }
}

fn legacy_unlock_try_work(kind: &str, secret: &str) -> HostResult {
    // The proof belongs to the lock generation and session epoch standing when its verb starts.
    // A Lock, sign-out or account switch while the OS proof, probe or blocking move runs must
    // not be overridden by this late answer.
    let generation = crate::account_gate::room_lock_generation();
    let start_snapshot = crate::session::snapshot();
    let epoch = start_snapshot.epoch;
    if matches!(start_snapshot.note, crate::session::Note::LegacyUnlockOffer)
        && crate::bir_module::owner_room_lock_up()
    {
        tracing::warn!("locked older data offer refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    // The one older-data gate: an owner PIN owed and not yet given closes every older-data verb,
    // the first claim of every credential kind included. Nothing is consumed here: the file is
    // untouched, no credential retry is counted, and the claim record is never started.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data unlock refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    // Whether the owner PIN existed BEFORE this verb's claim: the successful legacy credential
    // binds the owner unlock only where no owner PIN existed (the real upgrade). Where one did,
    // the owner's own proof is what opened the room and no legacy credential ever stands in for it.
    let had_owner_pin = crate::bir_module::open_room_owner_pin_exists().unwrap_or(true);
    let credential = match kind {
        "pin" => bir_core::legacy_claim::LegacyCredential::Pin(secret),
        "authenticator" => bir_core::legacy_claim::LegacyCredential::AuthenticatorCode(secret),
        "recovery_key" => bir_core::legacy_claim::LegacyCredential::RecoveryKey(secret),
        "computer_login" => bir_core::legacy_claim::LegacyCredential::ComputerLogin {
            proven: crate::hooks::hooks().os_authenticate("open the older Buwiz Forms data"),
        },
        _ => {
            return Err(HostError::new(
                "the legacy credential kind is pin, authenticator, recovery_key or computer_login",
            ));
        }
    };
    let claimant = claimant_now()?;
    let claim = legacy_claim_now()?;
    let started = claim.start(&claimant);
    if matches!(
        &started,
        bir_core::legacy_claim::Start::Finished(bir_core::legacy_claim::Outcome::Done { .. })
    ) {
        let bir_core::legacy_claim::Start::Finished(outcome) = started else {
            unreachable!()
        };
        // A duplicate completion event after the move is success, never a second claim.
        crate::session::clear_offer_note();
        if !had_owner_pin {
            unlock_after_legacy_success(generation, epoch);
        }
        crate::session::post_menu_notice();
        return claim_outcome_result(outcome);
    }
    if matches!(&started, bir_core::legacy_claim::Start::Failed(_)) {
        let bir_core::legacy_claim::Start::Failed(failure) = started else {
            unreachable!()
        };
        return claim_outcome_result(failure.into());
    }
    if let bir_core::legacy_claim::Start::Locked(locked) = started {
        let ready = match locked.unlock(&claim, credential) {
            Ok(ready) => ready,
            Err(refused) => return Ok(refusal_fields(refused.reason().clone()).into()),
        };
        let ready = if kind == "pin" && !crate::bir_module::open_room_owner_pin_exists()? {
            let phc =
                bir_core::pin::hash(secret).map_err(|error| HostError::new(error.to_string()))?;
            ready.with_owner_pin_phc(phc)
        } else {
            ready
        };
        // The claim is blocking file and SQLite work, so it must not take the
        // application-level room mutex: session lock discipline makes that mutex innermost
        // and never held across this kind of work. The copy proof is settled inside core
        // before the rename; a worker row after it is room data, not copy evidence.
        let outcome = ready.claim(&claim);
        if matches!(outcome, bir_core::legacy_claim::Outcome::Done { .. }) {
            // The successful legacy credential is itself the owner's proof for this move — but only
            // where no owner PIN existed before the claim (the real upgrade). End the migration
            // note and unlock the already-open room in the same answer, so this launch continues
            // into the frame instead of returning to the legacy or owner-lock page.
            crate::session::clear_offer_note();
            if !had_owner_pin {
                unlock_after_legacy_success(generation, epoch);
            }
            crate::session::post_menu_notice();
        }
        return claim_outcome_result(outcome);
    }
    // A locked offer already carries exactly the gate and claim token this verb needs. Use that
    // object instead of starting a second overlapping claim; only reconstruct when the first read
    // was not that offer.
    let locked = match started {
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(
            locked,
        )) => locked,
        _ => locked_offer_now(&claim, &claimant)?,
    };
    if crate::bir_module::owner_room_lock_up() {
        tracing::warn!("locked older data offer refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    let offer = match locked.unlock(&claim, credential) {
        Ok(offer) => offer,
        Err(refused) => return Ok(refusal_fields(refused.reason().clone()).into()),
    };
    // The owner proof is already bound, and the legacy credential is verified. The merge may
    // write only into the room the offer itself claimed.
    // Read the session once here: a stale slot or an account switch during verification must
    // never turn the verified credential into a write into another room.
    let open_session = crate::session::snapshot();
    let mismatched = "the verified older data belongs to another account";
    let Some((handle, _, Some(open_room), _)) = &open_session.room else {
        return Err(HostError::new(mismatched));
    };
    if open_room != offer.room() {
        return Err(HostError::new(mismatched));
    }
    let room = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match offer.add(&claim, &room) {
        Ok(added) => {
            drop(room);
            crate::session::clear_offer_note();
            crate::session::post_menu_notice();
            Ok(HostObject::new()
                .field("kind", "ok")
                .field("wait_secs", 0)
                .field("profiles", added.profiles)
                .field("restored", added.restored)
                .field("kept", added.kept)
                .field("skipped", added.skipped)
                .into())
        }
        Err(failure) => {
            let detail = match failure {
                bir_core::legacy_claim::Failure::Transient(transient) => transient.detail,
                bir_core::legacy_claim::Failure::Permanent(permanent) => permanent.detail,
            };
            Err(HostError::new(detail))
        }
    }
}

fn legacy_unlock_not_mine() -> HostResult {
    // The one older-data gate: the persistent not-mine mark is never written under the owner lock.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data not-mine refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    let claimant = claimant_now()?;
    let claim = legacy_claim_now()?;
    match claim.start(&claimant) {
        bir_core::legacy_claim::Start::Locked(locked) => {
            locked.not_mine(&claim).map_err(offer_answer_error)?;
        }
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(offer)) => {
            offer.not_mine(&claim).map_err(offer_answer_error)?;
        }
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Open(offer)) => {
            offer.not_mine(&claim).map_err(offer_answer_error)?;
        }
        _ => return Err(HostError::new("the older data offer is not open now")),
    }
    crate::session::clear_offer_note();
    crate::session::post_menu_notice();
    Ok(HostValue::Null)
}

/// "Not now" (leave it locked): no answer is written, nothing is moved or marked — the note is
/// cleared for this open and the page returns on a later one, exactly as the offer page's Not now
/// leaves an unlocked file for the next launch. The file never changes here.
fn legacy_unlock_not_now() -> HostResult {
    // The one older-data gate, as not-mine's: even a dismissal waits for the owner proof.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data not-now refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before opening the older data",
        ));
    }
    crate::session::clear_offer_note();
    crate::session::post_menu_notice();
    Ok(HostValue::Null)
}

/// §A.3.6 Add: reconstruct the offer from the files, import it into the account room open now and
/// set the legacy file aside. The offer object is never kept across calls: a stale answer cannot
/// act on a file that changed underneath it.
fn empty_counts() -> HostObject {
    HostObject::new()
        .field("restored", 0)
        .field("kept", 0)
        .field("skipped", 0)
}

fn migration_offer_add() -> HostResult {
    // The offer's Add is not the first app's retry: a keychain refusal recorded against the
    // first app's database is cleared ONLY by the palette's "Look again" (legacy_first_app_retry),
    // so the next ordinary open after an Add finds the marker as the refusal left it and no
    // keychain prompt appears that nobody asked for.
    let stored = bir_core::cloud_account::load_stored_account()
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new("no one is signed in"))?;
    let claimant = bir_core::legacy_claim::Claimant {
        server_url: stored.server_url.clone(),
        user_id: stored.user_id.clone(),
        email: stored.email.clone(),
        practice: stored.practice,
    };
    // The answer acts only in the room the offer was made to. Read owner, note, room id and
    // handle in the session's one snapshot; never merge into whichever slot happens to be open later.
    let snap = crate::session::snapshot();
    let owner = crate::session::Owner::of_stored(&stored)
        .ok_or_else(|| HostError::new("the sign-in is not a room owner's"))?;
    if snap.owner.as_ref() != Some(&owner) {
        return Err(HostError::new(
            "the signed-in account changed; the offer is the account's it was made to",
        ));
    }
    let Some((_, _, Some(open_room), _)) = &snap.room else {
        return Err(HostError::new("the offered account room is not open now"));
    };
    let crate::session::Note::Offered { room: offered_room } = &snap.note else {
        return Err(HostError::new("the older data offer is not open now"));
    };
    if open_room != offered_room {
        return Err(HostError::new(
            "the open room is not the room the older data was offered to",
        ));
    }
    let claim = LegacyClaim::here().map_err(claim_read_error)?;
    let offer = match claim.start(&claimant) {
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Open(offer)) => {
            offer
        }
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(_)) => {
            return Err(HostError::new("unlock the older data first"));
        }
        bir_core::legacy_claim::Start::Nothing => {
            crate::session::clear_offer_note();
            return Ok(empty_counts().into());
        }
        _ => return Err(HostError::new("the older data offer is not open now")),
    };
    if let Err(error) = crate::account_gate::ensure_unlocked() {
        tracing::warn!("older data add refused before the owner room unlock");
        return Err(error);
    }
    let handle = crate::bir_module::open_database_slot_for(&snap)?;
    let room = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let added = offer.add(&claim, &room).map_err(|failure| {
        let detail = match failure {
            bir_core::legacy_claim::Failure::Transient(transient) => transient.detail,
            bir_core::legacy_claim::Failure::Permanent(permanent) => permanent.detail,
        };
        HostError::new(detail)
    })?;
    drop(room);
    crate::session::clear_offer_note();
    tracing::info!(
        profiles = added.profiles,
        "older tax profiles added to the account room"
    );
    Ok(HostObject::new()
        .field("restored", added.restored)
        .field("kept", added.kept)
        .field("skipped", added.skipped)
        .into())
}

fn migration_offer_answer(arguments: &HostArguments) -> HostResult {
    // The one older-data gate closes the whole verb, Not now and No included: even those
    // answers change the claim's/session's truth, so none of them may act before the owner proof.
    if crate::bir_module::owner_pin_lock_up() {
        tracing::warn!("older data offer answer refused before the owner room unlock");
        return Err(HostError::new(
            "unlock the owner room before answering about the older data",
        ));
    }
    let answer = arguments.string(0)?;
    match answer {
        "not_now" => {
            crate::session::clear_offer_note();
            return Ok(empty_counts().into());
        }
        "add" => return migration_offer_add(),
        "no" => {}
        _ => return Err(HostError::new("the offer answer is not_now, no, or add")),
    }
    // X2: the answer runs only for the account the offer was made to, in the room it was made in.
    // The note is in the phase, so the snapshot's one read binds them by construction: an offer
    // note present means this open room IS the room it was made in.
    let snap = crate::session::snapshot();
    let bound = matches!(snap.note, crate::session::Note::Offered { .. }) && snap.room.is_some();
    if !bound {
        return Err(HostError::new(
            "the offer was not made to the account and room open now; the offer is the account's it was made to",
        ));
    }
    let layout = Layout::here();
    let legacy = layout.legacy_database();
    if !legacy.is_file() {
        crate::session::clear_offer_note();
        return Err(HostError::new("the file that was offered is gone"));
    }
    let stored = bir_core::cloud_account::load_stored_account()
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new("no one is signed in"))?;
    let owner = crate::session::Owner::of_stored(&stored)
        .ok_or_else(|| HostError::new("the sign-in is not a room owner's"))?;
    if snap.owner.as_ref() != Some(&owner) {
        return Err(HostError::new(
            "the signed-in account changed; the offer is the account's it was made to",
        ));
    }
    let claim = LegacyClaim::at(layout).map_err(claim_read_error)?;
    let claimant = bir_core::legacy_claim::Claimant {
        server_url: stored.server_url,
        user_id: stored.user_id,
        email: stored.email,
        practice: stored.practice,
    };
    let failure_detail = |failure: bir_core::legacy_claim::Failure| match failure {
        bir_core::legacy_claim::Failure::Transient(transient) => transient.detail,
        bir_core::legacy_claim::Failure::Permanent(permanent) => permanent.detail,
    };
    match claim.start(&claimant) {
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Open(offer)) => {
            offer.not_mine(&claim).map_err(offer_answer_error)?;
        }
        bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(offer)) => {
            offer.not_mine(&claim).map_err(offer_answer_error)?;
        }
        bir_core::legacy_claim::Start::Failed(failure) => {
            return Err(HostError::new(failure_detail(failure)));
        }
        _ => {
            crate::session::clear_offer_note();
            return Err(HostError::new("the file that was offered is gone"));
        }
    }
    crate::session::clear_offer_note();
    Ok(HostValue::Null)
}

/// The sign-out confirm's count (§A.5): the open room's Queued returns, plus any send in flight —
/// a number, never a name. Zero while no room is open, so the confirm does not show.
fn returns_waiting_count() -> HostResult {
    let count = match crate::session::snapshot().room {
        None => 0,
        Some((handle, _, _, _)) => {
            let guard = match bir_core::lock_timing::lock(&handle) {
                Ok(guard) => guard,
                Err(_) => return Ok(HostValue::Number(0.0)),
            };
            let summaries = guard.list_all_queued_submissions().unwrap_or_default();
            let open_prefix = crate::open_room::job_key_prefix();
            let active: Vec<String> = bir_core::background_cron::get_active_jobs()
                .lock()
                .map(|jobs| jobs.iter().cloned().collect())
                .unwrap_or_default();
            waiting_count(&summaries, active.iter().map(String::as_str), &open_prefix)
        }
    };
    // X6: a plain number, as the declaration says and the page compares — the object it used to
    // return made `waiting > 0` false forever, so the sign-out count and the notice never showed.
    Ok(HostValue::Number(count as f64))
}

/// Distinct returns the sign-out confirm counts: a queued row is one whether or not its send
/// already holds the active-job key, an active submission key is one even after the row left
/// Queued, and generic background jobs (`job:N`) are never returns.
fn waiting_count<'a>(
    summaries: &[bir_core::forms::FormDraftSummary],
    active_jobs: impl Iterator<Item = &'a str>,
    room_prefix: &str,
) -> i64 {
    let mut waiting = std::collections::HashSet::new();
    for summary in summaries {
        if summary.status == bir_core::forms::FilingStatus::Queued {
            waiting.insert(bir_core::background_cron::submission_job_key(
                &summary.form_code,
                &summary.tin,
                summary.taxable_year,
                summary.month,
                summary.quarter,
            ));
        }
    }
    for key in active_jobs {
        if bir_core::background_cron::room_of_job_key(key) == room_prefix
            && let Some((_, inner)) = key.split_once('|')
            && inner.starts_with("form:")
        {
            waiting.insert(inner.to_owned());
        }
    }
    waiting.len() as i64
}

/// The Settings row's copy state (§A.3.8): the pre-rooms zip of this room's claim — kept until the
/// date the rule lets it go, or "kept" with the reason when the rule already keeps it for good.
fn safety_copy_status() -> HostResult {
    let layout = Layout::here();
    let claim = match LegacyClaim::at(layout) {
        Ok(claim) => claim,
        Err(_) => return Ok(HostObject::new().field("kind", "none").into()),
    };
    let record = match claim.record() {
        Ok(Some(record)) => record,
        _ => return Ok(HostObject::new().field("kind", "none").into()),
    };
    // X5: the record is the device's one claim, but the row belongs in this account's row only
    // while the move it names IS this room — otherwise the person reads "safety copy kept" for
    // another account's move.
    let open_room = crate::session::snapshot()
        .room
        .and_then(|(_, _, room, _)| room.map(|room| room.as_str().to_owned()));
    if record.room.as_deref() != open_room.as_deref() {
        return Ok(HostObject::new().field("kind", "none").into());
    }
    let Some(zip) = &record.zip else {
        return Ok(HostObject::new().field("kind", "none").into());
    };
    if !std::path::Path::new(zip).is_file() {
        return Ok(HostObject::new().field("kind", "none").into());
    }
    // The rule's keep-until: the claim's done stamp plus ZIP_KEEP_DAYS. Reasons it is kept for good
    // read off the rule itself.
    match claim.zip_due(chrono::Utc::now()) {
        Ok(_) => Ok(HostObject::new().field("kind", "none").into()),
        Err(bir_core::legacy_claim::ZipKept::TooSoon { until }) => Ok(HostObject::new()
            .field("kind", "until")
            .field("stamp", until.timestamp())
            .into()),
        Err(reason) => Ok(HostObject::new()
            .field("kind", "kept")
            .field("reason", format!("{reason:?}"))
            .into()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use bir_core::db::Database;
    use bir_core::legacy_claim::{Record, Step};
    use bir_core::profile::TaxpayerType;
    use bir_core::rooms::Layout;
    use bir_core::tax_profile::{BranchFacts, NewTaxpayer};
    use gpui_shell::{HostArguments, HostModule, HostResult, HostValue};

    use super::{
        claim_read_error, legacy_unlock_not_mine, legacy_unlock_not_now, legacy_unlock_state,
        legacy_unlock_try, legacy_unlock_try_work, migration_try_again, offer_answer_error,
        register, unlock_after_legacy_success,
    };

    /// The OS proof is held open inside the verb. The synchronous host call must already have returned a
    /// future; the prompt itself runs on the named worker thread, never on the engine thread.
    #[test]
    fn legacy_computer_login_prompt_leaves_the_verbs_own_thread() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct BlockingOs {
            entered: std::sync::mpsc::Sender<(String, std::thread::ThreadId)>,
            release: Mutex<std::sync::mpsc::Receiver<()>>,
        }
        impl crate::hooks::Hooks for BlockingOs {
            fn os_authenticate(&self, _reason: &str) -> bool {
                let thread = std::thread::current();
                self.entered
                    .send((thread.name().unwrap_or_default().to_owned(), thread.id()))
                    .unwrap();
                self.release.lock().unwrap().recv().unwrap();
                false
            }
        }

        let _turn = crate::session::test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        write_stored("user-a");
        let (entered_send, entered) = std::sync::mpsc::channel();
        let (release_send, release) = std::sync::mpsc::channel();
        assert!(crate::hooks::install_hooks(BlockingOs {
            entered: entered_send,
            release: Mutex::new(release),
        }));
        let caller = std::thread::current().id();
        assert!(
            bir_core::cloud_account::load_stored_account()
                .unwrap()
                .is_some(),
            "the direct-claim scratch is signed in before the verb"
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("computer_login".into()),
            HostValue::Str(String::new()),
        ]))
        .expect("the async verb answers a future before the proof finishes");
        let (thread_name, worker) = entered
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("the OS proof starts");
        assert_eq!(thread_name, "legacy-os-proof");
        assert_ne!(worker, caller);
        release_send.send(()).unwrap();
        assert!(
            futures::executor::block_on(future).is_err(),
            "with no offered legacy claim the released proof reaches the ordinary refusal path"
        );
    }

    fn add_taxpayer(db: &Database, root: &str, name: &str) {
        db.create_taxpayer(NewTaxpayer {
            tin_root: root.into(),
            name: name.into(),
            taxpayer_type: TaxpayerType::Corporation,
            birth_date: None,
            head_office: BranchFacts {
                rdo_code: "040".into(),
                registered_address: "1 Example Street, Pasig".into(),
                zip_code: "1600".into(),
                phone: "0280000000".into(),
                email: "office@example.com".into(),
            },
        })
        .unwrap();
    }

    fn write_stored(user_id: &str) -> bir_core::cloud_account::StoredAccount {
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: format!("access-{user_id}"),
            refresh_token: format!("refresh-{user_id}"),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: user_id.into(),
            email: Some(format!("{user_id}@example.test")),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        stored
    }

    struct OfferScratch {
        _turn: bir_core::db::RoomPathTestTurn,
        layout: Layout,
        room: Arc<Mutex<Database>>,
        room_id: bir_core::rooms::RoomId,
        _folder: tempfile::TempDir,
    }

    fn offer_scratch() -> OfferScratch {
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());

        let server_url = "https://buwiz.example.test";
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: server_url.into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let owner = crate::session::Owner::of_stored(&stored).unwrap();
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        let room_path = layout.room_database(&room_id);
        let room_db = Database::open(&room_path).unwrap();
        add_taxpayer(&room_db, "123456788", "Room Owner");
        let room = Arc::new(Mutex::new(room_db));

        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Offered Profile");
        legacy_db.close().unwrap();

        let record = Record {
            stamp: "2026-11-28T00:00:00Z".into(),
            room: Some(room_id.as_str().into()),
            origin: Some(owner.origin.clone()),
            user_id: Some(owner.user_id.clone()),
            email: stored.email.clone(),
            step: Step::Done,
            done_at: Some("2026-11-28T00:00:00Z".into()),
            ..Record::default()
        };
        let conn = rusqlite::Connection::open(layout.device_db()).unwrap();
        conn.execute(
            "INSERT INTO migration (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                bir_core::legacy_claim::RECORD_KEY,
                serde_json::to_string(&record).unwrap()
            ],
        )
        .unwrap();
        drop(conn);

        crate::session::begin_open(owner, 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::Offered {
                    room: room_id.clone(),
                },
                count_opened: false,
            },
            Some((room.clone(), room_path.clone())),
        );
        assert_eq!(
            crate::session::snapshot().phase_kind,
            crate::session::PhaseKind::Open
        );
        OfferScratch {
            _turn,
            layout,
            room,
            room_id,
            _folder: folder,
        }
    }

    fn offer_answer(answer: &str) -> HostResult {
        let module = register(HostModule::new("bir"));
        module.call(
            "migration_offer_answer",
            &HostArguments::new([HostValue::Str(answer.into())]),
        )
    }

    fn sha256_path(path: &std::path::Path) -> String {
        use sha2::Digest;
        let mut file = std::fs::File::open(path).unwrap();
        let mut hash = sha2::Sha256::new();
        std::io::copy(&mut file, &mut hash).unwrap();
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn rewrite_claim_record(scratch: &OfferScratch, rewrite: impl FnOnce(&mut Record)) {
        let conn = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        let raw: String = conn
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                [bir_core::legacy_claim::RECORD_KEY],
                |row| row.get(0),
            )
            .unwrap();
        let mut record: Record = serde_json::from_str(&raw).unwrap();
        rewrite(&mut record);
        conn.execute(
            "UPDATE migration SET value = ?1 WHERE key = ?2",
            rusqlite::params![
                serde_json::to_string(&record).unwrap(),
                bir_core::legacy_claim::RECORD_KEY
            ],
        )
        .unwrap();
    }

    fn copy_legacy_to_a_new_inode(scratch: &OfferScratch) {
        let before = bir_core::safe_fs::file_id(&scratch.layout.legacy_database()).unwrap();
        let bytes = std::fs::read(scratch.layout.legacy_database()).unwrap();
        // Write the copy under a temporary name BEFORE removing the legacy
        // file: the old inode is still held while the new one is allocated,
        // so ext4 cannot hand it straight back (it does when the file is
        // removed first, and the positive control fails on Linux).
        let temporary = scratch.layout.legacy_database().with_extension("copying");
        std::fs::write(&temporary, bytes).unwrap();
        std::fs::remove_file(scratch.layout.legacy_database()).unwrap();
        std::fs::rename(&temporary, scratch.layout.legacy_database()).unwrap();
        assert_ne!(
            bir_core::safe_fs::file_id(&scratch.layout.legacy_database()).unwrap(),
            before,
            "positive control: the reappeared copy has a new file identity"
        );
    }

    fn sign_b_in(_scratch: &OfferScratch) {
        crate::session::sign_out();
        crate::session::permit_claim_threads();
        let stored_b = write_stored("user-b");
        let owner_b = crate::session::Owner::of_stored(&stored_b).unwrap();
        crate::session::begin_open(owner_b, 1, crate::session::OpenWhy::SignIn);
        crate::session::join_claim_threads();
    }

    fn delete_claim_record(scratch: &OfferScratch) {
        rusqlite::Connection::open(scratch.layout.device_db())
            .unwrap()
            .execute(
                "DELETE FROM migration WHERE key = ?1",
                [bir_core::legacy_claim::RECORD_KEY],
            )
            .unwrap();
    }

    fn lock_legacy_with_pin(layout: &Layout, root: &str, pin: &str) {
        let db = Database::open(layout.legacy_database()).unwrap();
        db.set_setting("access_mode", "solo").unwrap();
        db.set_setting("admin_tin_root", root).unwrap();
        db.set_taxpayer_pin_hash(root, Some(&bir_core::crypto::hash_pin(pin)))
            .unwrap();
        db.close().unwrap();
    }

    /// F2: the page's real verbs drive a direct locked first claim, not the test-only
    /// `LockedClaim::unlock` path. The old PIN opens the old data and becomes the room's
    /// first owner PIN when the account has none.
    #[test]
    fn direct_locked_first_claim_uses_the_real_unlock_verbs() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Offered Profile");
        legacy_db.close().unwrap();
        lock_legacy_with_pin(&layout, "723456788", "1357");
        let owner = crate::session::Owner {
            origin: bir_core::rooms::room_origin("https://buwiz.example.test").unwrap(),
            user_id: "user-a".into(),
            practice: false,
        };
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        let room_path = layout.room_database(&room_id);
        let room_handle = Arc::new(Mutex::new(Database::open(&room_path).unwrap()));
        let worker_room_handle = room_handle.clone();
        crate::session::begin_open(owner.clone(), 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::LegacyUnlock,
                count_opened: false,
            },
            Some((room_handle, room_path)),
        );
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::LegacyUnlock)
            ),
            "the page starts on legacy unlock"
        );

        assert!(
            bir_core::cloud_account::load_stored_account()
                .unwrap()
                .is_some(),
            "the direct-claim scratch is signed in before the verb"
        );
        // N3: a worker or host call may already hold the application-level room mutex.
        // The migration uses fresh SQLite connections and must not wait for that mutex;
        // before the lock-order fix this shape blocked before the first migration record.
        let held_room = worker_room_handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(futures::executor::block_on(future));
        });
        let moved_while_held = (0..100).any(|_| {
            let moved = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
                .and_then(|claim| claim.record())
                .ok()
                .flatten()
                .is_some_and(|record| record.step >= bir_core::legacy_claim::Step::Moved);
            if !moved {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            moved
        });
        assert!(
            moved_while_held,
            "the legacy claim waited for the application-level room mutex before its move"
        );
        drop(held_room);
        let answer = receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the direct locked claim completes once the room mutex is free")
            .expect("the direct locked claim completes");
        let HostValue::Object(fields) = answer else {
            panic!("the direct claim answers an object: {answer:?}");
        };
        assert_eq!(
            fields
                .iter()
                .find(|(key, _)| key == "kind")
                .map(|(_, value)| value),
            Some(&HostValue::Str("ok".into()))
        );
        let restored = fields
            .iter()
            .find(|(key, _)| key == "restored")
            .and_then(|(_, value)| match value {
                HostValue::Number(number) => Some(*number),
                _ => None,
            })
            .expect("the direct unlock answers its restored count");
        assert_eq!(restored, 1.0, "the user is told the real move count");
        for (key, expected) in [("kept", 0.0), ("skipped", 0.0)] {
            let value = fields
                .iter()
                .find(|(field, _)| field == key)
                .and_then(|(_, value)| match value {
                    HostValue::Number(number) => Some(*number),
                    _ => None,
                })
                .expect("the direct unlock answers every move count");
            assert_eq!(value, expected, "{key}");
        }
        assert!(
            layout.room_database(&room_id).is_file(),
            "the old data moved into the room"
        );
        assert!(
            crate::session::migration_state().is_none(),
            "the same launch leaves the legacy-unlock page after the move"
        );
        assert!(
            crate::account_gate::room_unlocked(),
            "the successful legacy credential unlocks the owner room in the same launch"
        );
        assert!(
            !layout.legacy_database().exists(),
            "the verified original is no longer at the legacy path"
        );
        let room = Database::open(layout.room_database(&room_id)).unwrap();
        let profiles = room.list_profiles().unwrap();
        assert!(
            profiles
                .iter()
                .any(|profile| profile.tin.full() == "72345678800000"),
            "the old profile opened in the claiming account"
        );
        room.close().unwrap();
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        bir_core::platform::set_device_dir_override(None);
    }

    /// The stuck cell the matrix machine found, red first: a PIN-bearing older file opened with
    /// the RECOVERY KEY (the person no longer knows the old PIN). The claim writes no owner PIN,
    /// so if the legacy PIN rows survive, the next launch asks for a 4-digit PIN nobody knows and
    /// the written-down key is used up. The RULE: a legacy PIN the person did not type at the claim
    /// is never the owner's credential afterwards — its rows do not survive the claim.
    #[test]
    fn claim_by_recovery_key_retires_the_legacy_pin_the_person_never_typed() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Offered Profile");
        legacy_db.close().unwrap();
        lock_legacy_with_pin(&layout, "723456788", "1357");
        // The written-down key the person still holds, in the file exactly as the old install wrote it.
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        legacy_db
            .set_setting(
                "admin_recovery_key_hash",
                &bir_core::crypto::hash_recovery_key("ABCD-EFGH-JKLM-NPQR"),
            )
            .unwrap();
        legacy_db.close().unwrap();
        let owner = crate::session::Owner {
            origin: bir_core::rooms::room_origin("https://buwiz.example.test").unwrap(),
            user_id: "user-a".into(),
            practice: false,
        };
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        let room_path = layout.room_database(&room_id);
        let room_handle = Arc::new(Mutex::new(Database::open(&room_path).unwrap()));
        crate::session::begin_open(owner.clone(), 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::LegacyUnlock,
                count_opened: false,
            },
            Some((room_handle, room_path)),
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("recovery_key".into()),
            HostValue::Str("ABCD-EFGH-JKLM-NPQR".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future).expect("the recovery-key claim completes");
        let HostValue::Object(fields) = answer else {
            panic!("the claim answers an object: {answer:?}");
        };
        assert_eq!(
            fields
                .iter()
                .find(|(key, _)| key == "kind")
                .map(|(_, value)| value),
            Some(&HostValue::Str("ok".into())),
            "the recovery key opens the older data: {fields:?}"
        );
        // The claim end state, read as the next launch reads it: no owner PIN was written
        // (the key is no PIN), and the legacy PIN the person never typed is GONE — so the
        // lock page has no 4-digit ghost to ask for.
        let room_db = Database::open(layout.room_database(&room_id)).unwrap();
        let leftover_pin = room_db.taxpayer_credentials("723456788").unwrap().pin_hash;
        assert!(
            leftover_pin.is_none(),
            "a legacy PIN the person did not type at the claim never survives it"
        );
        let store = bir_core::rooms::device_store_here();
        let lock = bir_core::owner_lock::owner_lock(&store, &room_id).unwrap();
        assert!(
            lock.and_then(|lock| lock.pin_phc).is_none(),
            "no owner PIN either: the next page is Set a PIN for this device, not a ghost lock"
        );
        room_db.close().unwrap();
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        bir_core::platform::set_device_dir_override(None);
    }

    /// Lock-out proof (b): the owner PIN comes first, then the old PIN finishes the move. The
    /// page sequence the shell sees is pinned too: no migration page while the owner room is
    /// locked, the legacy-unlock page right after the owner proof.
    #[test]
    fn owner_pin_then_old_pin_moves_the_locked_first_claim() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = attack_scratch_locked_first_claim();
        assert!(
            crate::session::migration_state().is_none(),
            "the legacy page shows before the owner proof"
        );
        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the owner proof binds"
        );
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::LegacyUnlock)
            ),
            "the legacy page does not follow the owner unlock: {:?}",
            crate::session::migration_state()
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future)
            .expect("the old PIN is refused after the owner proof");
        let HostValue::Object(fields) = answer else {
            panic!("the claim answers an object: {answer:?}");
        };
        assert!(
            fields.iter().any(
                |(key, value)| key == "kind" && matches!(value, HostValue::Str(s) if s == "ok")
            ),
            "the old PIN did not finish the move after the owner proof: {fields:?}"
        );
        assert!(
            !scratch.layout.legacy_database().is_file(),
            "the moved file is still at the legacy path"
        );
        let room = Database::open(scratch.layout.room_database(&scratch.room_id)).unwrap();
        assert!(
            room.get_profile_by_tin("72345678800000").unwrap().is_some(),
            "the older data did not reach the room"
        );
        room.close().unwrap();
        attack_scratch_end();
    }

    /// Lock-out proof (c): an interrupted first claim (the durable record sits at Copied) on an
    /// account whose owner PIN is the very PIN the old file carries. Relaunch: no migration page
    /// while locked, the owner proof first, the old-file page after it, and the same PIN in that
    /// page finishes the move.
    #[test]
    fn interrupted_first_claim_finishes_through_owner_pin_then_legacy_page() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = attack_scratch_locked_first_claim();
        // The interruption: the durable claim record names this account's room at the Copied step.
        let record = Record {
            stamp: "2026-11-28T00:00:00Z".into(),
            room: Some(scratch.room_id.as_str().into()),
            origin: Some("https://buwiz.example.test".into()),
            user_id: Some("user-a".into()),
            email: Some("user-a@example.test".into()),
            step: Step::Copied,
            ..Record::default()
        };
        rusqlite::Connection::open(scratch.layout.device_db())
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO migration (key, value) VALUES (?1, ?2)",
                rusqlite::params![
                    bir_core::legacy_claim::RECORD_KEY,
                    serde_json::to_string(&record).unwrap()
                ],
            )
            .unwrap();
        assert!(
            crate::session::migration_state().is_none(),
            "the legacy page shows before the owner proof"
        );
        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the owner proof binds"
        );
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::LegacyUnlock)
            ),
            "the legacy page does not follow the owner unlock: {:?}",
            crate::session::migration_state()
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future)
            .expect("the old PIN is refused on the resumed claim");
        let HostValue::Object(fields) = answer else {
            panic!("the claim answers an object: {answer:?}");
        };
        assert!(
            fields.iter().any(
                |(key, value)| key == "kind" && matches!(value, HostValue::Str(s) if s == "ok")
            ),
            "the interrupted claim did not finish: {fields:?}"
        );
        let room = Database::open(scratch.layout.room_database(&scratch.room_id)).unwrap();
        assert!(
            room.get_profile_by_tin("72345678800000").unwrap().is_some(),
            "the interrupted claim's data did not reach the room"
        );
        room.close().unwrap();
        attack_scratch_end();
    }

    /// The other half of the gate: the silent claim of an UNLOCKED older file, skipped at the
    /// open decision because the owner PIN was owed, runs when the owner proof lands — the file
    /// is moved and its data is in the room, exactly as a no-PIN sign-in would have done it.
    #[test]
    fn ready_first_claim_completes_after_the_owner_unlock() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        // The older file carries NO lock: the silent-claim shape.
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Ready Profile");
        legacy_db.close().unwrap();
        let owner = crate::session::Owner {
            origin: bir_core::rooms::room_origin("https://buwiz.example.test").unwrap(),
            user_id: "user-a".into(),
            practice: false,
        };
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        let device = rusqlite::Connection::open(layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![room_id.as_str(), "owner-pin-phc", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        drop(device);
        let room_path = layout.room_database(&room_id);
        let room_handle = Arc::new(Mutex::new(Database::open(&room_path).unwrap()));
        crate::session::begin_open(owner.clone(), 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        // The gated open decision commits the plain room: no note, the file untouched.
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::None,
                count_opened: false,
            },
            Some((room_handle, room_path)),
        );
        assert!(layout.legacy_database().is_file());
        assert!(!crate::account_gate::room_unlocked());
        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the owner proof binds"
        );
        assert!(
            !layout.legacy_database().is_file(),
            "the silent claim did not run when the owner proof landed"
        );
        let room = Database::open(layout.room_database(&room_id)).unwrap();
        assert!(
            room.get_profile_by_tin("72345678800000").unwrap().is_some(),
            "the silent claim's data did not reach the room after the owner proof"
        );
        room.close().unwrap();
        attack_scratch_end();
    }

    /// ATTACK REVIEW scratch: the first-claim shape with an owner PIN configured in the device
    /// store and no owner proof given. The legacy file is PIN-locked, the room empty, the note
    /// LegacyUnlock — everything the page needs, but the owner room is still locked.
    struct AttackScratch {
        layout: Layout,
        room_id: bir_core::rooms::RoomId,
        _folder: tempfile::TempDir,
    }

    fn attack_scratch_locked_first_claim() -> AttackScratch {
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Offered Profile");
        legacy_db.close().unwrap();
        lock_legacy_with_pin(&layout, "723456788", "1357");
        let owner = crate::session::Owner {
            origin: bir_core::rooms::room_origin("https://buwiz.example.test").unwrap(),
            user_id: "user-a".into(),
            practice: false,
        };
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        let device = rusqlite::Connection::open(layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![room_id.as_str(), "owner-pin-phc", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        drop(device);
        let room_path = layout.room_database(&room_id);
        let room_handle = Arc::new(Mutex::new(Database::open(&room_path).unwrap()));
        crate::session::begin_open(owner.clone(), 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::LegacyUnlock,
                count_opened: false,
            },
            Some((room_handle, room_path)),
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "positive control: no owner proof was given before the verb"
        );
        AttackScratch {
            layout,
            room_id,
            _folder: folder,
        }
    }

    fn attack_scratch_end() {
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        bir_core::platform::set_device_dir_override(None);
    }

    /// ATTACK REVIEW: the old PIN is a legacy credential — it may act only where no owner proof
    /// is owed. With an owner PIN configured and the owner room still locked, the first-claim
    /// verb must refuse before touching anything.
    #[test]
    fn attack_first_claim_old_pin_refuses_while_the_owner_room_is_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = attack_scratch_locked_first_claim();
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future);
        let merged = matches!(&answer, Ok(HostValue::Object(fields)) if fields.iter().any(|(key, value)| key == "kind" && matches!(value, HostValue::Str(s) if s == "ok")));
        assert!(
            !merged,
            "RULE BREAK: the old PIN merged the older data while the owner room was locked"
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "RULE BREAK: the old PIN bound the owner unlock"
        );
        assert!(
            legacy_unlock_state().is_err(),
            "RULE BREAK: the state verb ran claim start under the owner lock"
        );
        assert!(
            migration_try_again().is_err(),
            "RULE BREAK: migration retry acted under the owner lock"
        );
        assert!(
            scratch.layout.legacy_database().is_file(),
            "a refused claim must leave the legacy file in place"
        );
        attack_scratch_end();
    }

    /// ATTACK REVIEW: "Not mine" writes a persistent mark against the account. Under the owner
    /// lock nothing about older data may act, so the mark must not be written.
    #[test]
    fn attack_not_mine_writes_no_mark_while_the_owner_room_is_locked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = attack_scratch_locked_first_claim();
        let answer = legacy_unlock_not_mine();
        assert!(
            answer.is_err(),
            "RULE BREAK: not-mine acted while the owner room was locked"
        );
        let conn = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        let mark: Option<String> = conn
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                [bir_core::legacy_claim::NOT_MINE_KEY],
                |row| row.get(0),
            )
            .ok();
        let rooms: Vec<String> = mark
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        assert!(
            !rooms.iter().any(|id| id == scratch.room_id.as_str()),
            "RULE BREAK: the not-mine mark was written under the owner lock"
        );
        attack_scratch_end();
    }

    /// ATTACK REVIEW (not for merge): the first-claim path is reached by `computer_login` while the
    /// account HAS an owner PIN in the device store but an empty room file. The rule under test:
    /// a device login may open only a room that holds nothing else, and it must never stand in for
    /// the owner PIN. The break: the verb neither refuses nor asks the owner proof, and
    /// `unlock_after_legacy_success` binds the full owner unlock — the session is owner-unlocked
    /// without the owner PIN ever being presented.
    #[test]
    fn attack_computer_login_first_claim_binds_owner_unlock_with_a_pin_set() {
        if crate::test_isolation::isolate() {
            return;
        }
        struct YesOs;
        impl crate::hooks::Hooks for YesOs {
            fn os_authenticate(&self, _reason: &str) -> bool {
                true
            }
        }
        assert!(crate::hooks::install_hooks(YesOs));
        let _turn = crate::session::test_turn();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-a".into(),
            refresh_token: "refresh-a".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        })
        .unwrap();
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let legacy_db = Database::open(layout.legacy_database()).unwrap();
        add_taxpayer(&legacy_db, "723456788", "Offered Profile");
        legacy_db.close().unwrap();
        lock_legacy_with_pin(&layout, "723456788", "1357");
        let owner = crate::session::Owner {
            origin: bir_core::rooms::room_origin("https://buwiz.example.test").unwrap(),
            user_id: "user-a".into(),
            practice: false,
        };
        let room_id = bir_core::rooms::room_id_for(&owner.origin, &owner.user_id);
        std::fs::create_dir_all(layout.room_dir(&room_id)).unwrap();
        // The account HAS an owner PIN (the device-store owner_lock row), but the room file is
        // still empty of the account's data: the first-claim shape.
        let device = rusqlite::Connection::open(layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![room_id.as_str(), "owner-pin-phc", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        drop(device);
        let room_path = layout.room_database(&room_id);
        let room_handle = Arc::new(Mutex::new(Database::open(&room_path).unwrap()));
        crate::session::begin_open(owner.clone(), 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: room_id.clone(),
                note: crate::session::Note::LegacyUnlock,
                count_opened: false,
            },
            Some((room_handle, room_path)),
        );
        assert!(
            !crate::account_gate::room_unlocked(),
            "positive control: no owner proof was given before the verb"
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("computer_login".into()),
            HostValue::Str(String::new()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future);
        let merged = matches!(&answer, Ok(HostValue::Object(fields)) if fields.iter().any(|(key, value)| key == "kind" && matches!(value, HostValue::Str(s) if s == "ok")));
        assert!(
            !merged || !crate::account_gate::room_unlocked(),
            "RULE BREAK: a device login merged the older data and bound the owner unlock with no owner PIN ever presented (merged={merged}, room_unlocked={})",
            crate::account_gate::room_unlocked()
        );
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        crate::account_gate::set_unlocked(false);
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        bir_core::platform::set_device_dir_override(None);
    }

    /// #1067: a locked offer is unlocked through the same verb as a first claim. The verb uses
    /// the offer object its first start already returned; reconstructing it makes the fresh start
    /// look like another claim and the page answers "the locked older data offer is not open now".
    #[test]
    fn locked_offer_unlock_reaches_the_offer_import() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        lock_legacy_with_pin(&scratch.layout, "723456788", "1357");
        let device = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![scratch.room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    scratch.room_id.as_str(),
                    "owner-pin-phc",
                    "2026-01-01T00:00:00Z"
                ],
            )
            .unwrap();
        drop(device);
        assert!(
            crate::bir_module::database_handle().is_err(),
            "positive control: the owner-locked room refuses data before the owner proof"
        );
        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "the owner proof binds the room before the locked offer is answered"
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future).expect("the locked offer unlocks");
        let HostValue::Object(fields) = answer else {
            panic!("the offer unlock answers an object: {answer:?}");
        };
        assert_eq!(
            fields
                .iter()
                .find(|(key, _)| key == "kind")
                .map(|(_, value)| value),
            Some(&HostValue::Str("ok".into()))
        );
        assert!(
            crate::account_gate::room_unlocked(),
            "the merge leaves the already-proven owner room open"
        );
        assert!(
            !scratch.layout.legacy_database().exists(),
            "the offered file is set aside after its import"
        );
    }

    /// An unlocked offer waits behind the owner lock: the note is still the room's, but the
    /// page is not reachable while the room is locked. Once the owner proof opens the room,
    /// the same offer returns and Add imports into that room.
    #[test]
    fn an_unlocked_offer_waits_for_the_owner_unlock_then_adds() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let device = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![scratch.room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    scratch.room_id.as_str(),
                    "owner-pin-phc",
                    "2026-01-01T00:00:00Z"
                ],
            )
            .unwrap();
        drop(device);
        crate::account_gate::set_unlocked(false);
        assert!(
            crate::session::migration_state().is_none(),
            "the unlocked offer is reachable before the owner unlock"
        );
        for answer in ["not_now", "no"] {
            assert!(
                offer_answer(answer).is_err(),
                "the hidden offer answer {answer} acted before the owner unlock"
            );
        }
        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the owner proof binds this room"
        );
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::Offered)
            ),
            "the offer did not return after the owner unlock"
        );
        offer_answer("add").expect("Add imports after the owner unlock");
        let room = scratch.room.lock().unwrap();
        assert!(room.get_profile_by_tin("72345678800000").unwrap().is_some());
    }

    /// A locked offer is still an offer: the legacy credential proves the older file, never the
    /// occupied room's owner lock. While that lock is up the page and verb stay closed, consume
    /// nothing, and count no retry; after the owner proof the same legacy PIN may merge.
    #[test]
    fn a_locked_offer_waits_for_the_owner_unlock_before_its_legacy_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        lock_legacy_with_pin(&scratch.layout, "723456788", "1357");
        let device = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        device
            .execute(
                "INSERT INTO rooms (room_id, origin, user_id, email, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![scratch.room_id.as_str(), "https://buwiz.example.test", "user-a", "user-a@example.test", "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        device
            .execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![
                    scratch.room_id.as_str(),
                    "owner-pin-phc",
                    "2026-01-01T00:00:00Z"
                ],
            )
            .unwrap();
        drop(device);

        crate::session::sign_out();
        crate::session::permit_claim_threads();
        let stored_a = write_stored("user-a");
        let owner_a = crate::session::Owner::of_stored(&stored_a).unwrap();
        crate::session::begin_open(owner_a, 1, crate::session::OpenWhy::SignIn);
        crate::session::join_claim_threads();
        assert!(
            crate::bir_module::database_handle().is_err(),
            "positive control: the owner-locked room refuses ordinary data"
        );
        assert!(
            crate::session::migration_state().is_none(),
            "the locked offer is reachable before the owner unlock"
        );
        let failures_before = bir_core::rooms::DeviceStore::open(&scratch.layout)
            .unwrap()
            .attempts(&bir_core::owner_lock::AttemptKey::legacy())
            .unwrap()
            .failures;

        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let error = futures::executor::block_on(future)
            .expect_err("the legacy PIN bypassed the occupied room's owner lock");
        assert!(
            error.message().contains("owner"),
            "the refusal does not name the owner unlock: {}",
            error.message()
        );
        assert!(scratch.layout.legacy_database().exists());
        let failures_after = bir_core::rooms::DeviceStore::open(&scratch.layout)
            .unwrap()
            .attempts(&bir_core::owner_lock::AttemptKey::legacy())
            .unwrap()
            .failures;
        assert_eq!(
            failures_after, failures_before,
            "the refusal consumed a retry"
        );

        let generation = crate::account_gate::room_lock_generation();
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the owner proof binds this room"
        );
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::LegacyUnlock)
            ),
            "the legacy unlock page did not return after the owner unlock"
        );
        let future = legacy_unlock_try(&HostArguments::new(vec![
            HostValue::Str("pin".into()),
            HostValue::Str("1357".into()),
        ]))
        .expect("the verb answers a future");
        let answer = futures::executor::block_on(future)
            .expect("the legacy PIN merges after the owner unlock");
        let HostValue::Object(fields) = answer else {
            panic!("the offer unlock answers an object: {answer:?}");
        };
        assert_eq!(
            fields
                .iter()
                .find(|(key, _)| key == "kind")
                .map(|(_, value)| value),
            Some(&HostValue::Str("ok".into()))
        );
        let room_handle = crate::session::snapshot().room.expect("the room is open").0;
        let room = room_handle.lock().unwrap();
        assert!(room.get_profile_by_tin("72345678800000").unwrap().is_some());
    }

    /// A lock taken while the credential's blocking move runs wins over the late success answer:
    /// the move may finish, but it must not reopen a room its session generation no longer owns.
    #[test]
    fn legacy_success_does_not_override_a_lock_during_the_move() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _scratch = offer_scratch();
        let generation = crate::account_gate::room_lock_generation();
        let epoch = crate::session::snapshot().epoch;
        assert!(
            crate::account_gate::unlock_room(generation, crate::account_gate::UnlockSubject::Owner)
                .unwrap(),
            "positive control: the same generation unlocks"
        );
        assert!(crate::account_gate::room_unlocked());
        crate::account_gate::lock_room_unlocked();
        assert!(!crate::account_gate::room_unlocked());
        unlock_after_legacy_success(generation, epoch);
        assert!(
            !crate::account_gate::room_unlocked(),
            "the late legacy success does not reopen the locked room"
        );
    }

    /// Add imports the offered file into the account's own room through the real migration verb,
    /// then takes the legacy file out of its old place.
    #[test]
    fn offer_add_imports_the_profile_and_sets_the_file_aside() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        offer_answer("add").expect("Add answers the offer");
        assert!(
            !scratch.layout.legacy_database().is_file(),
            "the consumed legacy file stayed in place"
        );
        assert!(crate::session::migration_state().is_none());
        let room = scratch.room.lock().unwrap();
        assert!(
            room.get_profile_by_tin("72345678800000").unwrap().is_some(),
            "Add did not import the offered profile"
        );
        assert!(
            room.list_taxpayers()
                .unwrap()
                .iter()
                .any(|taxpayer| taxpayer.taxpayer.tin_root == "723456788"),
            "Add did not group the offered profile into the taxpayer list Home reads"
        );
    }

    /// Add is not the first app's retry: a keychain refusal recorded against the first app's
    /// database survives it, and the next ordinary open answers from the marker without ever
    /// asking the key — no keychain prompt appears that nobody asked for. Only the palette's
    /// "Look again" clears a refusal.
    #[test]
    fn add_leaves_a_first_app_refusal_recorded_and_the_reopen_never_asks_the_key() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        // The first app's encrypted database, its key already refused: a definitive answer is
        // recorded in the marker against the content's fingerprint. The offered legacy file steps
        // aside for the recording, since its presence answers the staging before the key is asked.
        let first_app = scratch.layout.device_dir().join("first-app-source");
        std::fs::create_dir_all(&first_app).unwrap();
        std::fs::write(
            first_app.join("bir_data.db"),
            b"not a plain database, not readable here",
        )
        .unwrap();
        let aside = scratch.layout.device_dir().join("legacy-aside");
        std::fs::rename(scratch.layout.legacy_database(), &aside).unwrap();
        let definitive =
            |_: &std::path::Path| -> Result<String, bir_core::sqlcipher_import::KeyError> {
                Err(bir_core::sqlcipher_import::KeyError::Definitive(
                    "the keychain holds no key for it".to_owned(),
                ))
            };
        assert!(matches!(
            bir_core::sqlcipher_import::stage(&first_app, &scratch.layout, definitive),
            Err(bir_core::sqlcipher_import::ImportError::Key(_))
        ));
        std::fs::rename(&aside, scratch.layout.legacy_database()).unwrap();
        let marker = scratch.layout.device_dir().join("sqlcipher-import.json");
        let recorded = std::fs::read(&marker).expect("the refusal is recorded");
        offer_answer("add").expect("Add answers the offer");
        assert!(
            !scratch.layout.legacy_database().is_file(),
            "the consumed legacy file is set aside, so the next open's staging runs"
        );
        assert_eq!(
            std::fs::read(&marker).unwrap(),
            recorded,
            "Add left the first app's refusal recorded"
        );
        // The reopen: the marker answers, the key is never asked.
        let never = |_: &std::path::Path| -> Result<String, bir_core::sqlcipher_import::KeyError> {
            panic!("the key is not asked for")
        };
        assert_eq!(
            bir_core::sqlcipher_import::stage(&first_app, &scratch.layout, never).unwrap(),
            bir_core::sqlcipher_import::Staged::KeyRefused
        );
    }

    /// No is the real not-mine answer: no import, no move, no change to the file, and the offer note ends.
    #[test]
    fn b2removal_no_marks_the_offer_not_mine_without_touching_the_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let before = std::fs::read(scratch.layout.legacy_database()).unwrap();
        offer_answer("no").expect("No answers the offer");
        assert_eq!(
            std::fs::read(scratch.layout.legacy_database()).unwrap(),
            before
        );
        assert!(crate::session::migration_state().is_none());
        let room = scratch.room.lock().unwrap();
        assert!(room.get_profile_by_tin("72345678800000").unwrap().is_none());
    }

    /// Not now is a dismissal, never an answer: the file is untouched byte for byte, no not-mine
    /// mark is written, the note ends for this open — and the same file is offered again, so the
    /// page can come back on a later open.
    #[test]
    fn not_now_leaves_the_file_and_the_offer_alive() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let before = std::fs::read(scratch.layout.legacy_database()).unwrap();
        legacy_unlock_not_now().expect("Not now dismisses the page");
        assert_eq!(
            std::fs::read(scratch.layout.legacy_database()).unwrap(),
            before,
            "the file changed underneath a dismissal"
        );
        assert!(crate::session::migration_state().is_none());
        let conn = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        let marked: Option<String> = conn
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                rusqlite::params![bir_core::legacy_claim::NOT_MINE_KEY],
                |row| row.get(0),
            )
            .ok();
        assert!(
            marked.is_none(),
            "a dismissal wrote the permanent not-mine mark"
        );
        drop(conn);
        let room = scratch.room.lock().unwrap();
        assert!(room.get_profile_by_tin("72345678800000").unwrap().is_none());
        drop(room);
        // Positive control: nothing was answered, so the same file still starts as an offer.
        let stored = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .expect("signed in");
        let claimant = bir_core::legacy_claim::Claimant {
            server_url: stored.server_url,
            user_id: stored.user_id,
            email: stored.email,
            practice: stored.practice,
        };
        let claim = bir_core::legacy_claim::LegacyClaim::at(scratch.layout.clone()).unwrap();
        assert!(
            matches!(
                claim.start(&claimant),
                bir_core::legacy_claim::Start::Offer(_)
            ),
            "the offer did not survive a mere dismissal"
        );
    }

    /// Positive control for the absence proofs: the same reappeared file is still detected and
    /// offered when it carries neither the moved-file content mark nor a consumed mark.
    #[test]
    fn b2removal_an_unmarked_reappeared_file_is_offered_to_another_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        copy_legacy_to_a_new_inode(&scratch);
        sign_b_in(&scratch);
        assert!(
            matches!(
                crate::session::migration_state(),
                Some(crate::session::MigrationState::Offered)
            ),
            "positive control: the unmarked reappeared file was not offered"
        );
    }

    /// The legacy proof is room-scoped. If the account changes after that proof but before the
    /// merge chooses the open slot, the merge must refuse rather than write A's offered data into B.
    #[test]
    fn a_verified_offer_never_merges_into_a_switched_accounts_open_slot() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        lock_legacy_with_pin(&scratch.layout, "723456788", "1357");
        let stored_a = bir_core::cloud_account::load_stored_account()
            .unwrap()
            .expect("A is signed in");
        let claimant_a = bir_core::legacy_claim::Claimant {
            server_url: stored_a.server_url,
            user_id: stored_a.user_id,
            email: stored_a.email,
            practice: stored_a.practice,
        };
        let claim = bir_core::legacy_claim::LegacyClaim::at(scratch.layout.clone()).unwrap();
        let locked = match claim.start(&claimant_a) {
            bir_core::legacy_claim::Start::Offer(bir_core::legacy_claim::OfferStart::Locked(
                locked,
            )) => locked,
            started => panic!("A's occupied room must produce a locked offer: {started:?}"),
        };
        let offer = locked
            .unlock(
                &claim,
                bir_core::legacy_claim::LegacyCredential::Pin("1357"),
            )
            .expect("the correct legacy PIN verifies");

        crate::session::sign_out();
        let stored_b = write_stored("user-b");
        let owner_b = crate::session::Owner::of_stored(&stored_b).unwrap();
        crate::session::begin_open(owner_b, 1, crate::session::OpenWhy::SignIn);
        let epoch = crate::session::snapshot().epoch;
        let b_room_id = bir_core::rooms::room_id_for("https://buwiz.example.test", "user-b");
        std::fs::create_dir_all(scratch.layout.room_dir(&b_room_id)).unwrap();
        let b_path = scratch.layout.room_database(&b_room_id);
        let b_handle = Arc::new(Mutex::new(Database::open(&b_path).unwrap()));
        crate::session::commit(
            epoch,
            crate::session::Target::Room {
                room_id: b_room_id.clone(),
                note: crate::session::Note::None,
                count_opened: false,
            },
            Some((b_handle.clone(), b_path)),
        );
        assert_ne!(b_room_id, scratch.room_id);

        let slot = crate::bir_module::open_database_slot().expect("B's open slot");
        let b_db = slot.lock().unwrap();
        assert!(
            offer.add(&claim, &b_db).is_err(),
            "A's verified legacy credential wrote into B's open room slot"
        );
        assert!(
            b_db.get_profile_by_tin("72345678800000").unwrap().is_none(),
            "B's room received A's offered profile"
        );
    }

    /// The inverse race fails closed too: B is the stored sign-in and verifies B's offer, while
    /// A's room is still the session's open slot. The one session read and the offer's room must
    /// mismatch before any write reaches A.
    #[test]
    fn a_verified_offer_for_b_never_merges_into_as_still_open_slot() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        lock_legacy_with_pin(&scratch.layout, "723456788", "1357");
        write_stored("user-b");
        assert_eq!(
            crate::session::snapshot()
                .room
                .as_ref()
                .and_then(|room| room.2.as_ref()),
            Some(&scratch.room_id),
            "positive control: A's slot is still open after B's sign-in write"
        );

        let error = legacy_unlock_try_work("pin", "1357")
            .expect_err("B's verified legacy credential reached A's still-open room slot");
        assert!(
            error.message().contains("belongs to another account"),
            "the refusal is the ordinary other-account outcome: {}",
            error.message()
        );
        let a_db = scratch.room.lock().unwrap();
        assert!(
            a_db.get_profile_by_tin("72345678800000").unwrap().is_none(),
            "A's still-open slot received B's offered profile"
        );
        drop(a_db);
        assert!(
            scratch.layout.legacy_database().exists(),
            "a refused merge must not consume the legacy file"
        );
    }

    /// A copy of a file the claim record says A already moved is nothing for B: never Ready, never offered.
    #[test]
    fn b2removal_a_moved_files_copy_is_never_offered_to_another_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let sha256 = sha256_path(&scratch.layout.legacy_database());
        rewrite_claim_record(&scratch, |record| {
            record.step = Step::Done;
            record.raw_sha256 = Some(sha256);
        });
        copy_legacy_to_a_new_inode(&scratch);
        sign_b_in(&scratch);
        assert_eq!(
            crate::session::snapshot().phase_kind,
            crate::session::PhaseKind::Open
        );
        assert!(
            crate::session::migration_state().is_none(),
            "B was offered A's moved file: {:?}",
            crate::session::migration_state()
        );
        let (b_handle, _, b_room, _) = crate::session::snapshot().room.expect("B's room");
        assert_ne!(b_room.expect("B's room id"), scratch.room_id);
        let b_db = b_handle.lock().unwrap();
        assert!(b_db.get_profile_by_tin("72345678800000").unwrap().is_none());
    }

    /// The offer page never receives the machine user's path from the claim store; the raw
    /// store error proves the path exists and stays only in the log.
    #[test]
    fn offer_errors_never_carry_os_paths() {
        if crate::test_isolation::isolate() {
            return;
        }
        let path = std::path::PathBuf::from("<home>/private/device.db");
        let raw = path.to_string_lossy().to_string();
        let errors = [
            bir_core::rooms::DeviceStoreError::Unreadable {
                path: path.clone(),
                reason: "not sqlite".into(),
            },
            bir_core::rooms::DeviceStoreError::Newer {
                path: path.clone(),
                version: 99,
            },
            bir_core::rooms::DeviceStoreError::Lost(path.clone()),
        ];
        for error in errors {
            assert!(
                error.to_string().contains(&raw),
                "positive control: the raw store error has a path"
            );
            let page = claim_read_error(error);
            assert!(!page.message().contains(&raw), "{}", page.message());
        }
        let error = bir_core::rooms::DeviceStoreError::Unreadable {
            path,
            reason: "not sqlite".into(),
        };
        let page = offer_answer_error(error);
        assert!(!page.message().contains(&raw), "{}", page.message());
    }

    #[test]
    fn try_again_runs_from_the_blocked_page_without_signing_out() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::account_session::clear_stored().unwrap();
        bir_core::account_session::reset_owner_cache_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        let room_id = bir_core::rooms::room_id_for("https://buwiz.example.test", "user-blocked");
        bir_core::rooms::DeviceStore::open(&layout)
            .unwrap()
            .add_room(&bir_core::rooms::RoomRecord {
                room_id: room_id.clone(),
                origin: "https://buwiz.example.test".into(),
                user_id: "user-blocked".into(),
                email: Some("user-blocked@example.test".into()),
                created_at: "2026-12-03T00:00:00+00:00".into(),
                from_legacy: false,
                practice: false,
            })
            .unwrap();
        layout.create_room_dir(&room_id).unwrap();
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: "https://buwiz.example.test".into(),
            access_token: "access-user-blocked".into(),
            refresh_token: "refresh-user-blocked".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-blocked".into(),
            email: Some("user-blocked@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let owner = crate::session::Owner::of_stored(&stored).unwrap();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::session::begin_open(
            owner,
            crate::bir_module::this_engine(),
            crate::session::OpenWhy::SignIn,
        );
        let epoch = crate::session::snapshot().epoch;
        crate::session::commit(
            epoch,
            crate::session::Target::Blocked(crate::session::Blocked::Transient {
                copy_saved: false,
                detail: "the test's transient".into(),
            }),
            None,
        );
        assert_eq!(
            crate::session::snapshot().phase_kind,
            crate::session::PhaseKind::Blocked
        );
        assert!(crate::session::snapshot().room.is_none());
        register(HostModule::new("bir"))
            .call("migration_try_again", &HostArguments::new(vec![]))
            .unwrap();
        bir_core::platform::set_device_dir_override(None);
        drop(folder);
    }

    /// The content-keyed consumed mark protects B even when the consumed file returns with a new inode.
    #[test]
    fn b2removal_a_consumed_same_bytes_copy_is_never_offered_to_another_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let sha256 = sha256_path(&scratch.layout.legacy_database());
        let conn = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO migration (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                bir_core::legacy_claim::OFFER_CONSUMED_KEY,
                serde_json::json!({
                    "room": scratch.room_id.as_str(),
                    "sha256": sha256,
                    "state": "imported"
                })
                .to_string()
            ],
        )
        .unwrap();
        drop(conn);
        copy_legacy_to_a_new_inode(&scratch);
        sign_b_in(&scratch);
        assert_eq!(
            crate::session::snapshot().phase_kind,
            crate::session::PhaseKind::Open
        );
        assert!(
            crate::session::migration_state().is_none(),
            "B was offered A's consumed file: {:?}",
            crate::session::migration_state()
        );
    }

    /// The 1699c37e mark was a serialized FileId. It is unknown now, never a start failure.
    #[test]
    fn b2removal_an_old_format_consumed_mark_never_breaks_start() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = offer_scratch();
        let conn = rusqlite::Connection::open(scratch.layout.device_db()).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO migration (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                bir_core::legacy_claim::OFFER_CONSUMED_KEY,
                serde_json::json!({ "volume": 1, "index": 2 }).to_string()
            ],
        )
        .unwrap();
        drop(conn);
        let claim = bir_core::legacy_claim::LegacyClaim::at(scratch.layout.clone()).unwrap();
        let claimant = bir_core::legacy_claim::Claimant {
            server_url: "https://buwiz.example.test".into(),
            user_id: "user-a".into(),
            email: Some("user-a@example.test".into()),
            practice: false,
        };
        assert!(
            matches!(
                claim.start(&claimant),
                bir_core::legacy_claim::Start::Offer(_)
            ),
            "the old-format mark broke start"
        );
    }
    fn summary(id: i64) -> bir_core::forms::FormDraftSummary {
        bir_core::forms::FormDraftSummary {
            id,
            tin: "12345678900000".into(),
            form_code: "2551Q".into(),
            taxable_year: 2026,
            quarter: Some(1),
            month: None,
            status: bir_core::forms::FilingStatus::Queued,
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn the_sign_out_count_is_distinct_returns_and_never_background_jobs() {
        if crate::test_isolation::isolate() {
            return;
        }
        let send = bir_core::background_cron::submission_job_key(
            "2551Q",
            "12345678900000",
            2026,
            None,
            Some(1),
        );
        let active = [
            format!("room:a|{send}"),
            "room:a|job:42".into(),
            "room:b|form:2551Q:99999999999999:2026:1".into(),
        ];
        assert_eq!(
            super::waiting_count(&[summary(1)], active.iter().map(String::as_str), "room:a"),
            1
        );
        assert_eq!(
            super::waiting_count(&[], active.iter().map(String::as_str), "room:a"),
            1
        );
        assert_eq!(
            super::waiting_count(&[], ["room:a|job:42"].into_iter(), "room:a"),
            0
        );
    }
}
