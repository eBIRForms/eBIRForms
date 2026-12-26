//! The `bir` host module: the JavaScript-facing bridge into bir-core.
//!
//! Everything here crosses the boundary as `HostValue` — JSON-shaped records,
//! never Rust types. Functions are synchronous (main thread, no engine
//! re-entry); slow work (SFTP, exports) gets an `async_function` in a later
//! slice. The database opens lazily through `open_live_database` so
//! `BIR_DATABASE_PATH` keeps working for tests across both shell hosts.

use std::cell::RefCell;

use bir_core::db::{self, Database};
use bir_core::forms::FORM_REGISTRY;
#[cfg(test)]
use bir_core::forms::dry_run::is_dry_run;
use bir_core::forms::queueable::QueueableForm as _;
use gpui_shell::{HostError, HostModule, HostObject, HostResult, HostValue};

use crate::auth_limiter;

thread_local! {
    static DATABASE: RefCell<Option<std::sync::Arc<std::sync::Mutex<Database>>>> =
        const { RefCell::new(None) };
    /// The handle holds an in-memory placeholder because [`reset_database`]
    /// let go of the live file; the next call reopens the file into it.
    static RELEASED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The read-only connection behind [`with_reader`], opened with the
    /// writer and dropped with it. Only this thread reads through it, so it
    /// needs no mutex: that is what keeps its reads off the worker's lock.
    static READER: RefCell<Option<std::rc::Rc<Database>>> = const { RefCell::new(None) };
    /// The open room's generation the reader belongs to (A3a): a new generation reinstalls it.
    static READER_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The shared handle behind [`with_database`], exposed for host functions
/// whose work must *release* the lock mid-call — the inbox poller re-locks
/// internally during an IMAP fetch, so `check_inbox_now` clones this Arc,
/// drops its guard, then polls.
///
/// The handle is never replaced afterwards (a database import reopens the
/// file *inside* it). [`open_database_at_launch`] starts the submission
/// worker on it once the account gate is open, so the worker sees the same
/// database as the page.
///
/// Open or reuse this engine's database. Does not check the account gate and
/// does not start the submission worker, except to finish a launch that found
/// the database held ([`open_database_at_launch`]) once the gate is open.
/// Cloud-account settings use this while the filing UI is still locked.
pub(crate) fn open_database_slot() -> Result<std::sync::Arc<std::sync::Mutex<Database>>, HostError>
{
    open_database_slot_for(&crate::session::snapshot())
}

/// P3: the one-snapshot open. The caller's OWN session snapshot decides the room — a verb that
/// already snapshotted the machine passes it in, so an Opening→Open racing the read can never
/// pair the old owner and epoch with the new room.
pub(crate) fn open_database_slot_for(
    session: &crate::session::Snap,
) -> Result<std::sync::Arc<std::sync::Mutex<Database>>, HostError> {
    // A test's ephemeral injection, or this thread's already-open single-room handle, first: rooms
    // mode never populates the thread-local slot, so a filled one is never a room's stale twin.
    if let Some(handle) = DATABASE.with(|slot| slot.borrow().clone()) {
        if RELEASED.get() {
            let (mut database, _path, _recovered) =
                db::open_live_database().map_err(|error| HostError::new(error.to_string()))?;
            install_reader(&mut database);
            *bir_core::lock_timing::lock(&handle)
                .map_err(|_| HostError::new("database lock poisoned"))? = database;
            RELEASED.set(false);
        }
        return Ok(handle);
    }
    // A3a (§A.4): the open room is the slot, read from the machine. The handle is never replaced
    // inside an old Arc; a new room is a new Arc with a new generation, and the reader follows it.
    if let Some((handle, generation, _, _)) = &session.room {
        let (handle, generation) = (handle.clone(), *generation);
        if READER_GENERATION.with(std::cell::Cell::get) != generation {
            // F15: a poisoned room mutex must not keep the old reader — recover the guard and
            // reinstall; the database behind a poisoned lock is still the room's one connection.
            let mut guard = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            install_reader(&mut guard);
            READER_GENERATION.with(|slot| slot.set(generation));
        }
        return Ok(handle);
    }
    // Rooms mode (every real install): the room is the only slot — nothing opens the legacy file
    // off the slot, before the claim or behind the gate's back. Single-room mode (a named database
    // in a debug or test run) keeps the file path open of before.
    if bir_core::db::single_room_database().is_none() {
        return Err(HostError::new(
            "no room is open: the filing UI is behind a migration page or the gate",
        ));
    }
    let mut opened = false;
    let handle = DATABASE.with(|slot| {
        let mut slot = slot.borrow_mut();
        match slot.as_ref() {
            None => {
                let (mut database, _path, _recovered) =
                    db::open_live_database().map_err(|error| HostError::new(error.to_string()))?;
                install_reader(&mut database);
                let handle = std::sync::Arc::new(std::sync::Mutex::new(database));
                // Listed before anything else can use it. (The open itself took the owner lock
                // earlier: `owner_lock_released` reads true until here.)
                LIVE_HANDLES
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(std::sync::Arc::downgrade(&handle));
                *slot = Some(handle);
                opened = true;
            }
            Some(handle) if RELEASED.get() => {
                let (mut database, _path, _recovered) =
                    db::open_live_database().map_err(|error| HostError::new(error.to_string()))?;
                install_reader(&mut database);
                *bir_core::lock_timing::lock(handle)
                    .map_err(|_| HostError::new("database lock poisoned"))? = database;
                RELEASED.set(false);
            }
            Some(_) => {}
        }
        Ok::<_, HostError>(slot.as_ref().expect("database opened").clone())
    })?;
    if opened {
        // A new handle: its own end, its own owner lock.
        ENGINE_SHUT_DOWN.with(|done| done.set(false));
        // LAUNCH_PENDING is single-room mode's (§9): in rooms mode the machine's commit starts
        // the worker, and a launch that found the room held is begin_open's retry, not this.
        if bir_core::db::single_room_database().is_some()
            && LAUNCH_PENDING.with(std::cell::Cell::get)
            && crate::account_gate::is_unlocked()
        {
            launch_on(handle.clone());
        }
    }
    Ok(handle)
}

/// Open the read-only connection for `database`, just opened, in place of
/// any earlier one. One that fails to open is logged, and reads wait on the
/// writer's lock as they did before there was a reader.
fn install_reader(database: &mut Database) {
    let reader = database.open_reader().unwrap_or_else(|error| {
        tracing::error!(
            %error,
            "read-only connection not opened; reads wait on the submission worker's lock"
        );
        None
    });
    READER.with(|slot| *slot.borrow_mut() = reader.map(std::rc::Rc::new));
}

fn drop_reader() {
    READER.with(|slot| slot.borrow_mut().take());
}

/// The shared handle behind [`with_database`]. Refuses while the Buwiz
/// account gate is locked. The first unlocked open is what
/// [`open_database_at_launch`] uses to start the submission worker.
pub fn database_handle() -> Result<std::sync::Arc<std::sync::Mutex<Database>>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    open_database_slot()
}

/// Whether the open room has an owner credential and that lock is still up.
pub(crate) fn owner_room_lock_up() -> bool {
    !open_room_has_no_lock_configured().unwrap_or(false) && !crate::account_gate::room_unlocked()
}

/// Whether the locked room has an owner credential (a client credential never counts).
pub(crate) fn owner_credential_lock_up() -> bool {
    if crate::account_gate::room_unlocked() {
        return false;
    }
    let Some(room) = crate::session::snapshot()
        .room
        .and_then(|(_, _, room, _)| room)
        .or_else(bir_core::db::open_room_id)
    else {
        return false;
    };
    let store = bir_core::rooms::device_store_here();
    let owner_configured = bir_core::owner_lock::owner_lock(&store, &room)
        .ok()
        .flatten()
        .is_some_and(|lock| lock.pin_phc.is_some() || lock.biometrics_on);
    let (legacy_pin, legacy_totp) = filing_admin_lock_kinds().unwrap_or((None, false));
    owner_configured || legacy_pin.is_some() || legacy_totp
}

/// Whether the named room already has an owner PIN in this device's lock store. A read failure
/// fails shut (treated as configured): the older-data gate errs on the side of the owner proof.
pub(crate) fn owner_pin_configured_for(room: &bir_core::rooms::RoomId) -> bool {
    let store = bir_core::rooms::device_store_here();
    match bir_core::owner_lock::owner_lock(&store, room) {
        Ok(lock) => lock.is_some_and(|lock| lock.pin_phc.is_some()),
        Err(_) => true,
    }
}

/// The one older-data gate: the account HAS an owner PIN and the room is not yet unlocked by the
/// owner. While it holds, nothing about older data is reachable or acts — no first claim of any
/// credential kind, no silent claim, no not-mine mark; the offers already wait the same way.
pub(crate) fn owner_pin_lock_up() -> bool {
    match bir_core::db::open_room_id() {
        Some(room) => owner_pin_configured_for(&room) && !crate::account_gate::room_unlocked(),
        None => false,
    }
}

/// Whether a room — the machine's open room, or legacy mode's single-room slot — is open.
pub(crate) fn room_is_open() -> bool {
    crate::session::snapshot().room.is_some()
        || bir_core::db::open_room_id().is_some()
        || bir_core::db::single_room_database().is_some()
        || DATABASE.with(|slot| slot.borrow().is_some())
}

/// Whether the filing file itself holds a credential a lock page can check: the admin's, or any client's.
fn database_has_lock_configured(db: &Database, legacy: bool) -> Result<bool, HostError> {
    let mode = access_mode(db)?;
    if legacy && mode.is_none() {
        return Ok(false);
    }
    if let Some(mode) = &mode {
        match read_admin_credentials(db, mode)? {
            AdminCredentialRead::Present(credentials)
                if credentials.pin_hash.is_some() || credentials.totp_secret.is_some() =>
            {
                return Ok(true);
            }
            // The setup already chose solo and named its administrator. If that row is
            // gone, the state is corrupt and the room stays locked; absence of the row is
            // never proof that the file was unlocked.
            AdminCredentialRead::MissingSolo(_) => return Ok(true),
            AdminCredentialRead::Present(_) => {}
        }
    }
    for taxpayer in db.list_taxpayers().map_err(db_error)? {
        let credentials = taxpayer_credentials(db, &taxpayer.taxpayer.tin_root)?;
        if credentials.pin_hash.is_some() || credentials.totp_secret.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the open room has no lock the host could ever check. Rooms mode reads the room's owner lock in
/// `device.db` and the client credentials in its filing file; legacy mode reads the filing file's access mode.
/// A lost lock store is a lock, never "no lock".
pub(crate) fn open_room_has_no_lock_configured() -> Result<bool, HostError> {
    if let Some(room) = crate::session::snapshot()
        .room
        .and_then(|(_, _, room, _)| room)
        .or_else(bir_core::db::open_room_id)
    {
        let store = bir_core::rooms::device_store_here();
        let lost = bir_core::owner_lock::store_lost(&store, &room).unwrap_or(true);
        if lost {
            return Ok(false);
        }
        let owner_lock_configured = bir_core::owner_lock::owner_lock(&store, &room)
            .map_err(|error| HostError::new(error.to_string()))?
            .is_some_and(|lock| lock.pin_phc.is_some() || lock.biometrics_on);
        if owner_lock_configured || crate::owner_lock_module::first_pin_proof_required(&room) {
            return Ok(false);
        }
        return with_account_database(|db| Ok(!database_has_lock_configured(db, false)?));
    }
    with_account_database(|db| Ok(!database_has_lock_configured(db, true)?))
}

/// The calling thread's own slot when one is filled — a test's ephemeral
/// database, or single-room mode's handle — re-opened through
/// [`open_database_slot`] when the worker's end released it. Rooms mode never
/// fills the thread-local slot, so a filled one is never a room's stale twin
/// and verb resolution must prefer it over the process-wide room: a test's
/// ephemeral database has to win off the room even while another test's
/// session holds one open.
pub(crate) fn thread_slot_handle()
-> Result<Option<std::sync::Arc<std::sync::Mutex<Database>>>, HostError> {
    if DATABASE.with(|slot| slot.borrow().is_some()) {
        return open_database_slot().map(Some);
    }
    Ok(None)
}

/// The submission worker that runs now: at most one per process, owned by
/// the engine (the thread with the database slot) that started it. Its
/// engine's end ([`shutdown_for_quit`]) stops it and empties the slot, so the
/// next engine of the same process (an Android relaunch, an iOS scene that
/// reconnects) starts one of its own.
static SUBMISSION_WORKER: std::sync::Mutex<Option<SubmissionWorker>> = std::sync::Mutex::new(None);
/// Every database handle an engine of this process opened; one that is still
/// alive holds the owner lock ([`owner_lock_released`]).
static LIVE_HANDLES: std::sync::Mutex<Vec<std::sync::Weak<std::sync::Mutex<Database>>>> =
    std::sync::Mutex::new(Vec::new());
static SUBMISSION_WORKER_REFUSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// The boot generation of the process's door engines. `prepare_engine` advances it, so a quit
/// fence can end with the engine whose quit raised it instead of refusing every later engine.
static SUBMISSION_WORKER_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);
/// The quit watermark: starts whose initiating generation is this or older are terminal. It is
/// written under SUBMISSION_WORKER, the same section that advances the boot generation, so a start
/// either inserts before quit's take (and is taken) or is at or behind the watermark and refuses;
/// there is no replacement-worker gap between the two. Zero means no quit fence.
static SUBMISSION_WORKER_QUIT_WATERMARK: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static NEXT_ENGINE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How long an engine's end waits for its worker to stop before it drops
/// what is left (the same bound a desktop quit always had).
const WORKER_STOP_BOUND: std::time::Duration = std::time::Duration::from_secs(5);
const WORKER_THREAD_NAME: &str = "bir-submission-worker";
/// What dropping the worker's runtime may take once the bound is spent: tasks
/// are dropped, not waited for; this only covers a task that is inside a
/// blocking call at that moment.
const WORKER_DROP_GRACE: std::time::Duration = std::time::Duration::from_millis(250);
/// How long an engine's end waits for a holder outside the worker's runtime
/// (a blocking task that was mid-call when the runtime went) to let go of the
/// database before it falls back to "the owner lock releases when the process
/// exits".
const RELEASE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

thread_local! {
    /// This engine's number (0 until asked). No destructor, so the engine's
    /// end can read it while the thread's other locals are going.
    static ENGINE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The boot generation this engine's worker starts belong to. A reused OS thread gets a new
    /// one in prepare_engine, unlike its engine number.
    static ENGINE_WORKER_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// [`shutdown_for_quit`] already ran for the handle this engine opened
    /// last. Cleared when the engine opens a new handle.
    static ENGINE_SHUT_DOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The launch found the database held (an earlier engine or another
    /// copy still had it): the next open on this engine does what the launch
    /// could not, so "Try again" ends with a running worker.
    static LAUNCH_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A thread of the submission worker's own runtime. Blocking pool threads count too:
    /// shutdown waits for them, so they can never synchronously wait for that shutdown.
    static IN_SUBMISSION_WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn submission_worker_runtime_builder() -> tokio::runtime::Builder {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder.enable_all();
    builder.thread_name(WORKER_THREAD_NAME);
    builder.on_thread_start(|| IN_SUBMISSION_WORKER.with(|inside| inside.set(true)));
    builder
}

pub(crate) fn this_engine() -> u64 {
    ENGINE.with(|engine| {
        if engine.get() == 0 {
            engine.set(NEXT_ENGINE.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        }
        engine.get()
    })
}

/// One running worker: its loop and every task it spawned live on `runtime`,
/// so shutting the runtime down drops the clones of the engine's database
/// handle they hold. Not every clone: work inside a blocking call at that
/// moment (the calendar sync's blocking task, an inbox poll) keeps its clone
/// until the call returns. Both check the worker's stop between items, the
/// calendar sync holds only a `Weak` between calendars, and an inbox read or
/// write gives up after 30 s; [`release_database`] waits a short while for them.
pub(crate) struct SubmissionWorker {
    engine: u64,
    stop: bir_core::background_cron::CronStop,
    runtime: tokio::runtime::Runtime,
    /// Answers (or disconnects) once the worker loop has returned.
    finished: std::sync::mpsc::Receiver<()>,
}

impl SubmissionWorker {
    /// The loop returned by itself (a [`bir_core::background_cron::request_shutdown`]).
    fn loop_ended(&self) -> bool {
        !matches!(
            self.finished.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        )
    }

    /// Ask the loop to stop, wait for it up to `WORKER_STOP_BOUND`, then shut
    /// the runtime down without waiting for its tasks: a send still in flight
    /// is abandoned (its claim and "upload started" are already recorded, so
    /// it is settled later and never sent again blind). Returns whether the
    /// runtime is gone, its tasks (and their database handles) with it.
    fn stop_and_drop(self) -> bool {
        let deadline = std::time::Instant::now() + WORKER_STOP_BOUND;
        self.stop.stop();
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            self.finished.recv_timeout(WORKER_STOP_BOUND)
        {
            tracing::warn!(
                "submission worker did not stop within 5s; dropping it (a send in flight is abandoned)"
            );
        }
        let grace = deadline
            .saturating_duration_since(std::time::Instant::now())
            .max(WORKER_DROP_GRACE);
        // On a thread of its own: a runtime may not be shut down from inside
        // another runtime, and the engine's end can be inside one.
        let runtime = std::sync::Arc::new(std::sync::Mutex::new(Some(self.runtime)));
        let for_dropper = runtime.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let dropper = std::thread::Builder::new()
            .name("bir-submission-worker-drop".into())
            .spawn(move || {
                let taken = for_dropper
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                if let Some(runtime) = taken {
                    runtime.shutdown_timeout(grace);
                }
                let _ = tx.send(());
            });
        match dropper {
            Ok(_) => rx.recv_timeout(grace + WORKER_DROP_GRACE).is_ok(),
            Err(error) => {
                // Not dropped here: this thread may be inside a runtime, where
                // dropping one panics. Its tasks are left as they are.
                let taken = runtime
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                if let Some(runtime) = taken {
                    std::mem::forget(runtime);
                }
                tracing::warn!(
                    "submission worker not dropped: no thread to drop it on ({error}); its runtime is left running"
                );
                false
            }
        }
    }
}

/// The host refused sending for this process (the NSH door's send guard):
/// from now on no route starts the submission worker (the launch, a sign-in's
/// "session opened", anything that reaches [`open_database_at_launch`]). One
/// way: nothing clears it. A worker already running is not stopped; the host
/// sets this before anything opens the database.
pub fn refuse_submission_worker() {
    SUBMISSION_WORKER_REFUSED.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Whether [`refuse_submission_worker`] was called in this process.
pub fn submission_worker_refused() -> bool {
    SUBMISSION_WORKER_REFUSED.load(std::sync::atomic::Ordering::SeqCst)
}

/// The process's worker in rooms mode (§6): started at the first commit into Open or Legacy,
/// only woken at every later one — this is idempotent. The engine that asks is recorded, but the
/// worker no longer ends with it: shutdown_at_engine_end leaves it in rooms mode, and only quit
/// stops it (§8).
/// How often the commit's log maintenance ran — the item-9 test's evidence.
#[cfg(test)]
pub(crate) static LOG_MAINTENANCE_RUNS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(crate) fn ensure_worker_in_generation(
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    generation: u64,
) {
    start_submission_worker_in_generation(db.clone(), generation);
    // Item 9: launch log maintenance runs here, at the machine's commit, not only at the
    // launch's open — in rooms mode the launch's is_unlocked check is false until the commit,
    // so the maintenance never started. Same shape as launch_on's.
    let days = bir_core::lock_timing::lock(&db)
        .ok()
        .map(|guard| bir_core::log_files::retention_days(&guard));
    if let Some(days) = days {
        bir_core::log_files::remember_retention(days);
        let _ = bir_core::log_files::maintain(&bir_core::log_files::log_dir(), days);
        #[cfg(test)]
        LOG_MAINTENANCE_RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    // E3: the six-hour round too, once per process (spawn_retention's own Once) — launch_on
    // starts it in single-room mode; in rooms mode the commit is the only place it can start.
    #[cfg(not(test))]
    bir_core::log_files::spawn_retention();
}

#[cfg(test)]
static ROOM_SOURCE_AFTER_SNAPSHOT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<u64, Box<dyn FnOnce() + Send>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// The current stored account when it is the room owner's. Anything else — nobody stored,
/// another owner, or an unreadable store — is unknown, never a not-practice answer.
fn stored_account_for_owner(
    owner: &Option<bir_core::account_session::OwnerKey>,
) -> Option<bir_core::cloud_account::StoredAccount> {
    let owner = owner.as_ref()?;
    bir_core::cloud_account::load_stored_account_shared()
        .ok()
        .flatten()
        .filter(|stored| bir_core::account_session::OwnerKey::of(stored).as_ref() == Some(owner))
}

/// The submission worker's rooms-mode source. Every tick's room Arc, owner and epoch are read
/// from ONE machine snapshot; nothing is re-read from the newer session afterwards.
fn session_room_source() -> bir_core::background_cron::RoomSource {
    std::sync::Arc::new(|| {
        let snap = crate::session::snapshot();
        #[cfg(test)]
        ROOM_SOURCE_AFTER_SNAPSHOT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&snap.epoch)
            .map(|hook| hook());
        if !matches!(
            snap.phase_kind,
            crate::session::PhaseKind::Open | crate::session::PhaseKind::Legacy
        ) {
            return None;
        }
        let owner = snap.owner.map(|owner| bir_core::account_session::OwnerKey {
            origin: owner.origin,
            user_id: owner.user_id,
        });
        let epoch = snap.epoch;
        snap.room.map(|(handle, _generation, room_id, _path)| {
            let row_practice = room_id.as_ref().is_some_and(|room| {
                bir_core::rooms::device_store_here()
                    .with(false, |store| store.room(room))
                    .ok()
                    .flatten()
                    .flatten()
                    .is_some_and(|record| record.practice)
            });
            let stored = stored_account_for_owner(&owner);
            let now = bir_core::cloud_account::unix_now();
            let (practice, practice_evidence) = bir_core::account_session::practice_decision(
                row_practice,
                stored.as_ref(),
                owner.as_ref(),
                now,
            );
            let key = match room_id {
                Some(room) => format!("room:{}", room.as_str()),
                None => "legacy".to_owned(),
            };
            bir_core::background_cron::RoomTick {
                db: handle,
                key,
                owner,
                epoch,
                practice,
                practice_evidence,
            }
        })
    })
}

pub(crate) fn worker_start_generation() -> u64 {
    ENGINE_WORKER_GENERATION
        .try_with(|generation| generation.get())
        .ok()
        .filter(|generation| *generation != 0)
        .unwrap_or_else(|| SUBMISSION_WORKER_GENERATION.load(std::sync::atomic::Ordering::SeqCst))
}

fn worker_start_refused_for_quit(generation: u64) -> bool {
    let quitting = SUBMISSION_WORKER_QUIT_WATERMARK.load(std::sync::atomic::Ordering::SeqCst);
    quitting != 0 && generation <= quitting
}

/// Start `bir_core::background_cron` — queued submissions, their retries,
/// confirmation-inbox polls and scheduled jobs — on a Tokio runtime of its
/// own, owned by this engine. Nothing happens while a worker runs already
/// (this engine's, or another engine's that has not ended). It shares `db`,
/// the one owner-locked connection, rather than opening a second.
/// `BIR_SFTP_DRY_RUN` is read by the worker's transport, unchanged.
fn start_submission_worker(db: std::sync::Arc<std::sync::Mutex<Database>>) {
    let generation = worker_start_generation();
    start_submission_worker_in_generation(db, generation);
}

fn start_submission_worker_in_generation(
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    start_generation: u64,
) {
    if SUBMISSION_WORKER_REFUSED.load(std::sync::atomic::Ordering::SeqCst) {
        tracing::warn!("submission worker not started: the host refused sending in this process");
        return;
    }
    let ended = {
        let mut slot = SUBMISSION_WORKER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if worker_start_refused_for_quit(start_generation) {
            tracing::info!("submission worker not started: its engine is quitting");
            return;
        }
        if let Some(live) = slot.as_ref().filter(|worker| !worker.loop_ended()) {
            tracing::info!(
                engine = live.engine,
                "submission worker not started: one runs already (this engine's, or one whose engine has not ended)"
            );
            return;
        }
        slot.take()
    };
    // Out of the slot and its lock before it is stopped.
    if let Some(ended) = ended {
        ended.stop_and_drop();
    }
    // 16 MiB stacks: the relay client's send future (crates/bir-submit) overflows a default stack in a debug
    // build. The worker's loop and its tasks run on the runtime's threads.
    const WORKER_STACK: usize = 16 * 1024 * 1024;
    let runtime = match submission_worker_runtime_builder()
        .thread_stack_size(WORKER_STACK)
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!("submission worker not started: no Tokio runtime: {error}");
            return;
        }
    };
    let mut slot = SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if worker_start_refused_for_quit(start_generation) {
        tracing::info!("submission worker not started: its engine is quitting");
        runtime.shutdown_background();
        return;
    }
    if slot.is_some() {
        // Another engine started one while this one built its runtime.
        tracing::info!("submission worker not started: another engine started one meanwhile");
        runtime.shutdown_background();
        return;
    }
    let stop = bir_core::background_cron::CronStop::new();
    let (done, finished) = std::sync::mpsc::channel();
    // §A.4: the worker takes a room source, not the handle. In rooms mode each tick asks the open
    // room (None — a migration page, the gate, a sign-out — skips the tick); in single-room mode the
    // launch handle is the one room, as before.
    let source: bir_core::background_cron::RoomSource =
        if bir_core::db::single_room_database().is_some() {
            bir_core::background_cron::fixed_room_source(db)
        } else {
            session_room_source()
        };
    let cron = bir_core::background_cron::run_cron_jobs(source, stop.clone());
    runtime.spawn(async move {
        cron.await;
        let _ = done.send(());
    });
    *slot = Some(SubmissionWorker {
        engine: this_engine(),
        stop,
        runtime,
        finished,
    });
}

/// What an end found in the worker slot.
pub(crate) enum TakenWorker {
    None,
    /// Out of the slot, its loop already told to stop.
    Taken(SubmissionWorker),
    /// Another engine's, left running: the owner's number.
    Others(u64),
}

/// Take the submission worker out of its slot and tell its loop to stop:
/// `engine`'s (an engine's end), or with `None` whichever runs (a quit or an
/// update's restart ends the process's sending, whoever started it). Another
/// engine's worker stays. Does not log (see [`shutdown_at_engine_end`]).
fn take_worker_locked(slot: &mut Option<SubmissionWorker>, engine: Option<u64>) -> TakenWorker {
    match (slot.as_ref(), engine) {
        (None, _) => TakenWorker::None,
        (Some(other), Some(engine)) if other.engine != engine => TakenWorker::Others(other.engine),
        _ => match slot.take() {
            Some(worker) => {
                worker.stop.stop();
                TakenWorker::Taken(worker)
            }
            None => TakenWorker::None,
        },
    }
}

fn take_worker(engine: Option<u64>) -> TakenWorker {
    let mut slot = SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    take_worker_locked(&mut slot, engine)
}

/// Wait for a taken worker to stop and drop it (see [`SubmissionWorker::stop_and_drop`]).
/// Test-only: the next finish_worker panics, reproducing a dying finisher for #1033's proof.
#[cfg(test)]
pub(crate) static FINISH_WORKER_PANIC_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn finish_worker(taken: TakenWorker, ended: u64) {
    #[cfg(test)]
    if FINISH_WORKER_PANIC_FOR_TEST.swap(false, std::sync::atomic::Ordering::SeqCst) {
        panic!("the test's injected finish panic");
    }
    match taken {
        TakenWorker::None => {}
        TakenWorker::Others(owner) => tracing::info!(
            owner,
            ended,
            "an engine without a submission worker of its own ended; the running one ends with its own engine"
        ),
        TakenWorker::Taken(worker) => {
            if !worker.stop_and_drop() {
                tracing::warn!(
                    "submission worker not dropped in time; what it holds goes when it ends"
                );
            }
        }
    }
}

/// Whether the submission worker that runs now is this engine's (the thread
/// that asks). For the host's own checks and tests.
pub fn submission_worker_runs_for_this_engine() -> bool {
    let engine = this_engine();
    SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|worker| worker.engine == engine && !worker.loop_ended())
}

/// Stop the submission worker, whichever engine started it, and release this
/// engine's database (and with it the owner lock).
///
/// Quit (the menu, Cmd/Ctrl+Q, `process.exit`) and an update install call
/// this; the end of an engine thread calls [`shutdown_at_engine_end`]. The
/// worker is asked to stop and given 5 s; what is left of it is then dropped,
/// a send in flight with it, and this thread checkpoints and closes. A second
/// call for the same handle does nothing. Safe when the database was never
/// opened.
///
/// An update install calls it before starting the new process, because the
/// owner lock is a process-wide flock and the replacement cannot open the
/// database until this process has dropped it.
pub fn shutdown_for_quit() {
    if ENGINE_SHUT_DOWN.with(|done| done.replace(true)) {
        return;
    }
    LAUNCH_PENDING.with(|pending| pending.set(false));
    finish_worker(take_submission_worker_for_quit(), this_engine());
    release_taken(take_database_slot());
    // F9: the rooms-mode slot and the device guard go too — an update relaunch must not meet
    // this process's device guard or room lock.
    crate::open_room::release_all_for_quit();
}

/// [`shutdown_for_quit`] at an engine thread's end (the NSH door's guard,
/// which runs while the thread's locals are being destroyed). Only taking
/// this engine's slots happens on this thread; stopping the worker and
/// closing the database run on a thread of their own, waited for. They log,
/// and a log line reads thread locals of the logger's own (the fmt layer's
/// buffer) that this thread may have destroyed already: a log line here
/// panics, the panic hook's own log line panics again, and the process aborts.
pub fn shutdown_at_engine_end() {
    // No destructors on these three, so they are still there.
    if ENGINE_SHUT_DOWN.with(|done| done.replace(true)) {
        return;
    }
    LAUNCH_PENDING.with(|pending| pending.set(false));
    // §6: in rooms mode the worker is the process's, stopped only at quit — an engine's end
    // releases only that engine's thread-local reader. Single-room mode keeps the old path (§9).
    if bir_core::db::single_room_database().is_none() {
        drop_reader();
        return;
    }
    let engine = this_engine();
    // Taken and told to stop here, before anything can fail: a loop told to
    // stop ends at its next check, and its tasks end with their sends.
    let worker = take_worker(Some(engine));
    let slot = take_database_slot();
    let work = std::sync::Arc::new(std::sync::Mutex::new(Some((worker, slot))));
    let for_thread = work.clone();
    let ended = std::thread::Builder::new()
        .name("bir-engine-end".into())
        .spawn(move || {
            let taken = for_thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some((worker, slot)) = taken {
                finish_worker(worker, engine);
                release_taken(slot);
            }
        });
    match ended {
        Ok(thread) => {
            let _ = thread.join();
        }
        Err(_) => {
            // No thread to finish on, and nothing can log here. The handle is
            // dropped (the owner lock goes with it when it was the last
            // holder). The worker's runtime is not dropped on this thread, which
            // may not drop one: it is left to its stopped loop and its tasks.
            let taken = work
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some((worker, slot)) = taken {
                if let TakenWorker::Taken(worker) = worker {
                    std::mem::forget(worker.runtime);
                }
                drop(slot);
            }
        }
    }
}

/// Make this thread's database slots before its end guard (the NSH door
/// calls this as an engine boots). Thread locals go in reverse order of their
/// first use, so slots made first are still there when the guard runs; one
/// first used after it (a launch that found the database held, opened by Try
/// again) would be gone already, and the guard could not close it.
pub fn prepare_engine() {
    // The door calls this once as each engine boots. Advancing inside the worker slot's section
    // orders the boot against a quit take: a boot before the quit is inside its watermark, while a
    // boot after it gets a generation the watermark does not refuse.
    let generation = {
        let _slot = SUBMISSION_WORKER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        SUBMISSION_WORKER_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    };
    ENGINE_WORKER_GENERATION.with(|slot| slot.set(generation));
    DATABASE.with(|_| ());
    READER.with(|_| ());
}

/// What [`take_database_slot`] found in this thread's database slot.
enum TakenSlot {
    /// Destroyed before the engine's end ran (its handle dropped with it).
    Gone,
    Empty,
    Held(std::sync::Arc<std::sync::Mutex<Database>>),
}

/// Empty this thread's database slots, without logging (see
/// [`shutdown_at_engine_end`]). The reader is dropped here: it is this
/// thread's alone.
fn take_database_slot() -> TakenSlot {
    // `try_with`: at an engine thread's end a slot may already be gone, which
    // is not a reason to stop here.
    let _ = READER.try_with(|slot| slot.borrow_mut().take());
    match DATABASE.try_with(|slot| slot.borrow_mut().take()) {
        Err(_) => TakenSlot::Gone,
        Ok(None) => TakenSlot::Empty,
        Ok(Some(handle)) => {
            RELEASED.set(false);
            TakenSlot::Held(handle)
        }
    }
}

fn release_taken(slot: TakenSlot) {
    match slot {
        TakenSlot::Gone => {
            tracing::warn!(
                "database slot already gone at the engine's end; its handle went with it"
            );
        }
        TakenSlot::Empty => {}
        TakenSlot::Held(handle) => close_handle(handle),
    }
}

/// Close `handle` once this is its last holder, waiting up to `RELEASE_WAIT`
/// for any other to let go; past that, checkpoint and leave it to the last
/// holder (the owner lock goes when it does, at the latest when the process
/// exits).
fn close_handle(mut handle: std::sync::Arc<std::sync::Mutex<Database>>) {
    let deadline = std::time::Instant::now() + RELEASE_WAIT;
    loop {
        match std::sync::Arc::try_unwrap(handle) {
            Ok(mutex) => {
                let db = match mutex.into_inner() {
                    Ok(db) => db,
                    Err(poisoned) => poisoned.into_inner(),
                };
                // `close` drops the owner lock on both success and a failed
                // checkpoint: the fields were moved out, so the guard drops
                // when this function returns.
                if let Err(error) = db.close() {
                    tracing::warn!("database close failed: {error}");
                }
                return;
            }
            Err(shared) if std::time::Instant::now() < deadline => {
                handle = shared;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(shared) => {
                if let Ok(db) = shared.try_lock()
                    && let Err(error) = db.checkpoint()
                {
                    tracing::warn!("database checkpoint failed: {error}");
                }
                tracing::warn!(
                    "database still in use at the engine's end; the owner lock goes when the work holding it ends (a calendar sync after the Google call in flight, an inbox poll after the message in flight), or with the process"
                );
                return;
            }
        }
    }
}

/// The stored global-show chord, if a key is saved: `device_settings` first,
/// then the database this engine already has open (accounts-and-lock O1).
/// Does not open the database: a missing handle means "not set" there.
#[cfg(not(feature = "mas_build"))]
pub fn stored_global_hotkey() -> Option<String> {
    device_setting(GLOBAL_HOTKEY_SETTING).filter(|value| !value.is_empty())
}

/// The stored global-show chord's settings key.
const GLOBAL_HOTKEY_SETTING: &str = "global_hotkey_key";

/// A device-wide setting (accounts-and-lock PLAN §A.2, O1): the
/// `device_settings` value first; until one is there, the same key in the
/// database this engine has open (the legacy file before rooms). Never opens
/// the database. `Some("")` is a value.
pub fn device_setting(key: &str) -> Option<String> {
    if let Some(value) = bir_core::rooms::device_setting(key) {
        return Some(value);
    }
    let handle = DATABASE.with(|slot| slot.borrow().clone())?;
    let db = bir_core::lock_timing::lock(&handle).ok()?;
    db.get_setting(key).ok().flatten()
}

/// Write a device-wide setting: to `device_settings` from A1 on. Refused
/// while the account gate is locked, as the database write it replaces was.
/// A device store that cannot be used (lost, unreadable, newer) never makes
/// the write fail (A2, #423's review item 5): it then goes to the same key in
/// the open database, which every reader falls back to (O1).
fn set_device_setting(key: &str, value: &str) -> Result<(), HostError> {
    crate::account_gate::ensure_unlocked()?;
    ensure_not_client_scoped()?;
    // Always the draining write (#521 (3)): with a database open it first copies back whatever the fallback
    // still owes the store, so this write — never a stale pending value — is the newest one there; and a
    // successful store write drops the key's mark. With no database open nothing can drain, and the write
    // is the plain store write it always was.
    let write = |db: Option<&Database>| {
        bir_core::rooms::set_device_setting_or(key, value, db)
            .map(|_| ())
            .map_err(|error| HostError::new(error.to_string()))
    };
    if DATABASE.with(|slot| slot.borrow().is_some()) {
        with_database(|db| write(Some(db)))
    } else {
        write(None)
    }
}

/// Whether no database handle of this process is open any more: true once
/// every engine's handle has been closed or its last holder has let go.
/// Informational only, with no caller in the app (an update's relaunch does
/// not wait for it); the tests use it. It is not exact while an open is under
/// way: `open_live_database` takes the owner lock (and runs the migrations)
/// before the new handle is listed, so for that time it reads true although
/// the lock is held.
pub fn owner_lock_released() -> bool {
    let mut live = LIVE_HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    live.retain(|handle| handle.strong_count() > 0);
    live.is_empty()
}

/// Open the database when the shell launches; `host::run` calls this.
///
/// Also adopts the legacy log file and prunes to the user's retention, then
/// re-checks that every six hours (a thread that keeps no hold on the
/// database). When the database is held (an earlier engine of this process
/// still closing it, or another copy), the next open on this engine finishes
/// the launch.
pub fn open_database_at_launch() {
    if !crate::account_gate::is_unlocked() {
        return;
    }
    LAUNCH_PENDING.with(|pending| pending.set(false));
    match open_database_slot() {
        Ok(handle) => launch_on(handle),
        Err(error) => {
            LAUNCH_PENDING.with(|pending| pending.set(true));
            tracing::warn!("database not opened at launch: {}", error.message());
        }
    }
}

/// The launch's work on the opened database: the submission worker and the log retention.
fn launch_on(handle: std::sync::Arc<std::sync::Mutex<Database>>) {
    LAUNCH_PENDING.with(|pending| pending.set(false));
    start_submission_worker(handle.clone());
    let days = bir_core::lock_timing::lock(&handle)
        .ok()
        .map(|guard| bir_core::log_files::retention_days(&guard));
    if let Some(days) = days {
        // The round below reads the device store; until it has a value, this one.
        bir_core::log_files::remember_retention(days);
        let _ = bir_core::log_files::maintain(&bir_core::log_files::log_dir(), days);
    }
    // Not in test processes: the thread sleeps six hours between rounds. It
    // holds no database handle (accounts-and-lock I5).
    #[cfg(not(test))]
    bir_core::log_files::spawn_retention();
}

/// Take the process's submission worker for an owner-ending close. Rooms mode keeps one worker
/// across room opens while a session lives, but that worker's queued sends, polls and scheduled
/// jobs are account work: when the owner ends they must not run into the next account's sign-in.
/// The close takes it inside SESSION so the worker slot is empty before the sign-in machine
/// releases its lock; the session's close handoff then keeps the next claim and worker start
/// ordered after this worker's finish.
pub(crate) fn take_submission_worker_for_close() -> TakenWorker {
    take_worker(None)
}

/// Take the worker for quit and refuse starts initiated at or before the current generation. The
/// watermark and the take are one SUBMISSION_WORKER section: a concurrent start either inserts first
/// and is the worker taken here, or reaches its insertion check after this section and refuses. A
/// later engine boot advances the generation, so its own starts are not refused.
pub(crate) fn take_submission_worker_for_quit() -> TakenWorker {
    let mut slot = SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let generation = worker_start_generation();
    SUBMISSION_WORKER_QUIT_WATERMARK.fetch_max(generation, std::sync::atomic::Ordering::SeqCst);
    take_worker_locked(&mut slot, None)
}

#[cfg(test)]
pub(crate) fn reset_submission_worker_quitting_for_test() {
    SUBMISSION_WORKER_QUIT_WATERMARK.store(0, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
pub(crate) fn submission_worker_installed_for_test() -> bool {
    SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some()
}

/// Finish a worker taken by [`take_submission_worker_for_close`] after SESSION is released.
/// Inside the worker's own runtime the finish is handed to a blocking thread: waiting there for
/// the runtime drop deadlocks the task that must yield before the runtime can end.
pub(crate) fn finish_taken_submission_worker(
    taken: TakenWorker,
    after: impl FnOnce() + Send + 'static,
) {
    let ended = this_engine();
    if !IN_SUBMISSION_WORKER.with(|inside| inside.get()) {
        finish_worker(taken, ended);
        after();
        return;
    }
    // The stop signal itself does not block: send it before the handoff so the loop starts
    // ending even while the finisher thread is still being scheduled.
    if let TakenWorker::Taken(worker) = &taken {
        worker.stop.stop();
    }
    let work = std::sync::Arc::new(std::sync::Mutex::new(Some((taken, after))));
    let for_thread = work.clone();
    let spawned = std::thread::Builder::new()
        .name("bir-submission-worker-close".into())
        .spawn(move || {
            let taken = for_thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some((worker, after)) = taken {
                finish_worker(worker, ended);
                after();
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("submission worker close could not spawn its finisher: {error}");
        let taken = work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some((worker, after)) = taken {
            finish_worker(worker, ended);
            after();
        }
    }
}

/// Whether a submission worker runs in this process.
#[cfg(test)]
pub(crate) fn submission_worker_started() -> bool {
    SUBMISSION_WORKER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|worker| !worker.loop_ended())
}

#[cfg(test)]
thread_local! {
    static SUBMISSION_WORKER_WAKES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How many times this thread's host calls woke the submission worker.
#[cfg(test)]
pub(crate) fn submission_worker_wakes() -> u32 {
    SUBMISSION_WORKER_WAKES.with(std::cell::Cell::get)
}

/// Tell the submission worker the queue changed, so a queued return goes out
/// now rather than on the worker's next one-minute tick (the shell form screens
/// and the agent host do the same after Queue and Cancel queue).
pub fn wake_submission_worker() {
    #[cfg(test)]
    SUBMISSION_WORKER_WAKES.with(|wakes| wakes.set(wakes.get() + 1));
    bir_core::background_cron::wake();
}

/// One connection for the process — the same owner-lock discipline as painted
/// `bir` (a second app instance cannot take it while we hold it).
///
/// The submission worker shares this connection's lock, so a call here can
/// wait on it; a wait or hold past 250 ms is logged with the caller's line.
/// Reads that need not wait go through [`with_reader`].
#[track_caller]
pub(crate) fn with_database<R>(
    f: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    crate::account_gate::ensure_unlocked()?;
    with_account_database(f)
}

/// Database access for the Buwiz account itself: the server URL and nothing
/// that names a taxpayer. Allowed while the filing UI is locked.
#[track_caller]
pub(crate) fn with_account_database<R>(
    f: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    let handle = open_database_slot()?;
    let guard = bir_core::lock_timing::lock(&handle)
        .map_err(|_| HostError::new("database lock poisoned"))?;
    crate::client_handoff_module::migrate_client_handoff(&guard)?;
    f(&guard)
}

const CLIENT_SETTINGS_REFUSED: &str = "A taxpayer session cannot change this computer's settings.";

/// Refuse a computer-wide settings change while a taxpayer, not the owner or help desk, is signed in.
fn ensure_not_client_scoped() -> Result<(), HostError> {
    if crate::account_gate::client_scope()?.is_some() {
        Err(HostError::new(CLIENT_SETTINGS_REFUSED))
    } else {
        Ok(())
    }
}

/// While a client session is unlocked, computer-wide admin overrides stay refused; the new owner PIN proof is the way back.
fn ensure_owner_proof_allowed() -> Result<(), HostError> {
    if crate::account_gate::client_scope()?.is_some() && crate::account_gate::room_unlocked() {
        let helpdesk =
            with_lock_database(|db| Ok(matches!(access_mode(db)?, Some(AccessMode::Helpdesk))))?;
        if helpdesk {
            Ok(())
        } else {
            Err(HostError::new(CLIENT_SETTINGS_REFUSED))
        }
    } else {
        Ok(())
    }
}

fn client_credential_entry_blocked() -> bool {
    crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
        || crate::owner_lock_module::owner_pin_reset_proof_waiting_for_open_room()
}

/// Whether a client sign-in still belongs to the lock generation it captured before checking the
/// credential. Rechecked inside the room database write so a proof invalidated by a reset or owner
/// proof cannot write its client record after that proof has cleared the client truth.
fn client_sign_in_write_is_current(locks_then: u64) -> bool {
    crate::account_gate::room_lock_generation() == locks_then
}

/// The 9-digit taxpayer root of `tin`, by characters rather than bytes. Anything but ASCII digits is no root.
fn tin_root_chars(tin: &str) -> Option<String> {
    let root: String = tin.chars().filter(|ch| *ch != '-').take(9).collect();
    (root.len() == 9 && root.bytes().all(|byte| byte.is_ascii_digit())).then_some(root)
}

/// Whether `tin` belongs to the signed-in taxpayer scope. No scope means the owner/help desk is in.
fn client_scope_allows_tin(tin: &str) -> Result<bool, HostError> {
    Ok(crate::account_gate::client_scope()?
        .is_none_or(|scope| tin_root_chars(tin).as_deref() == Some(scope.as_str())))
}

/// Refuse a credential change outside the signed-in taxpayer scope.
fn ensure_client_scope_allows_tin(tin: &str) -> Result<(), HostError> {
    if client_scope_allows_tin(tin)? {
        Ok(())
    } else {
        Err(HostError::new(
            "A taxpayer session cannot change another taxpayer's sign-in.",
        ))
    }
}

/// Whether the open room already has its owner PIN in this device's lock store.
pub(crate) fn open_room_owner_pin_exists() -> Result<bool, HostError> {
    let Some(room) = bir_core::db::open_room_id() else {
        return Ok(false);
    };
    let store = bir_core::rooms::device_store_here();
    Ok(bir_core::owner_lock::owner_lock(&store, &room)
        .map_err(|error| HostError::new(error.to_string()))?
        .is_some_and(|lock| lock.pin_phc.is_some()))
}

/// Retire the legacy administrator PIN once an owner PIN exists. The old solo credential is the
/// root taxpayer row; the old help-desk credential is its setting. The owner PIN replaces both.
pub(crate) fn retire_legacy_admin_pin() -> Result<(), HostError> {
    with_lock_database(|db| {
        match access_mode(db)? {
            Some(AccessMode::Solo(root)) => {
                db.set_taxpayer_pin_hash(&root, None).map_err(db_error)?
            }
            Some(AccessMode::Helpdesk) => db.delete_setting(ADMIN_PIN_HASH).map_err(db_error)?,
            None => {}
        }
        Ok(())
    })
}

/// Whether `tin_root` is the solo administrator whose legacy PIN is retired by an owner PIN.
fn retired_solo_admin_pin(db: &Database, tin_root: &str) -> Result<bool, HostError> {
    Ok(
        matches!(access_mode(db)?, Some(AccessMode::Solo(root)) if root == tin_root)
            && open_room_owner_pin_exists()?,
    )
}

/// The filing file's administrator PIN hash, readable by the lock page while the room is locked.
pub(crate) fn filing_admin_pin_hash() -> Result<Option<String>, HostError> {
    Ok(filing_admin_lock_kinds()?.0)
}

/// Whether the filing file's administrator has a PIN or an authenticator, without exposing either secret.
pub(crate) fn filing_admin_lock_kinds() -> Result<(Option<String>, bool), HostError> {
    with_lock_database(|db| match access_mode(db)? {
        Some(mode) => {
            let credentials = admin_credentials(db, &mode)?;
            Ok((credentials.pin_hash, credentials.totp_secret.is_some()))
        }
        None => Ok((None, false)),
    })
}

/// Whether the filing file still carries the administrator recovery key. Its presence is lock-page metadata,
/// never the key itself.
pub(crate) fn filing_admin_recovery_key_configured() -> Result<bool, HostError> {
    with_lock_database(|db| Ok(setting(db, RECOVERY_KEY_HASH)?.is_some()))
}

/// Whether the filing file administrator's authenticator accepts `token`, without exposing the secret.
pub(crate) fn filing_admin_totp_matches(token: &str) -> Result<bool, HostError> {
    with_lock_database(|db| {
        Ok(match access_mode(db)? {
            Some(mode) => totp_matches(admin_credentials(db, &mode)?.totp_secret.as_deref(), token),
            None => false,
        })
    })
}

/// The lock page's database access: signed in, but deliberately not the room unlock it is itself opening.
pub(crate) fn with_lock_database<R>(
    f: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    crate::account_gate::ensure_signed_in()?;
    with_account_database(f)
}

/// A read on the read-only connection, so it does not wait for the
/// submission worker: WAL lets it read the last committed state while the
/// worker holds the writer. `f` runs in one read transaction, so it sees
/// one state across its queries, and after this thread's own committed
/// writes. Only for functions that read: the connection is `query_only`,
/// and a write sent to it fails rather than falling back to the writer.
///
/// With no reader, `f` runs on the writer under its lock, as every read did
/// before: an in-memory database (the tests' `use_ephemeral_database`) has
/// no file for a second connection, and a reader that failed to open was
/// logged by [`install_reader`].
#[track_caller]
pub(crate) fn with_reader<R>(
    f: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    crate::account_gate::ensure_unlocked()?;
    with_reader_ungated(f)
}

/// [`with_reader`] without the account gate: the client-scope guard reads the
/// sign-in record even while the account gate is closed, so a locked account
/// still fails closed instead of reading as owner.
pub(crate) fn with_reader_ungated<R>(
    f: impl FnOnce(&Database) -> Result<R, HostError>,
) -> Result<R, HostError> {
    // Opens the database, or reopens it after an import, with its reader.
    let handle = open_database_slot()?;
    match READER.with(|slot| slot.borrow().clone()) {
        Some(reader) => {
            bir_core::lock_timing::time(|| reader.read_snapshot(f)).map_err(db_error)?
        }
        None => {
            let guard = bir_core::lock_timing::lock(&handle)
                .map_err(|_| HostError::new("database lock poisoned"))?;
            f(&guard)
        }
    }
}

#[cfg(test)]
pub(crate) fn thread_database_slot_for_tests() -> Option<std::sync::Arc<std::sync::Mutex<Database>>>
{
    DATABASE.with(|slot| slot.borrow().clone())
}

/// Drop this thread's test database before its scratch folder is removed.
#[cfg(test)]
pub(crate) fn clear_thread_database_slot_for_tests() {
    drop(take_database_slot());
}

/// Tests install a fresh ephemeral database in this thread's slot, so each
/// test (one thread each) runs against its own scratch data and never opens
/// the live database through `BIR_DATABASE_PATH`.
#[cfg(test)]
thread_local! {
    static EPHEMERAL_TEST_TURNS: std::cell::RefCell<
        Vec<std::sync::RwLockReadGuard<'static, ()>>,
    > = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn use_ephemeral_database() {
    EPHEMERAL_TEST_TURNS.with(|turns| {
        let mut turns = turns.borrow_mut();
        if turns.is_empty() && !bir_core::db::room_path_test_write_held() {
            turns.push(bir_core::db::room_path_test_read());
        }
    });
    // Its device settings in memory too: never a device.db in a real folder. A scratch
    // database is a new room, never a continuation of a taxpayer session of the last one.
    bir_core::rooms::use_ephemeral_device_store();
    drop_reader();
    DATABASE.with(|slot| {
        *slot.borrow_mut() = Some(std::sync::Arc::new(std::sync::Mutex::new(
            Database::open_ephemeral().expect("ephemeral database opens"),
        )));
    });
    RELEASED.set(false);
}

/// `serde_json::Value` → `HostValue`. bir-core serializes cleanly; the
/// boundary keeps JSON's six shapes exactly.
pub fn json(value: serde_json::Value) -> HostValue {
    match value {
        serde_json::Value::Null => HostValue::Null,
        serde_json::Value::Bool(v) => HostValue::Bool(v),
        serde_json::Value::Number(v) => HostValue::Number(v.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(v) => HostValue::Str(v),
        serde_json::Value::Array(v) => HostValue::Array(v.into_iter().map(json).collect()),
        serde_json::Value::Object(v) => HostValue::Object(
            v.into_iter()
                .map(|(key, value)| (key, json(value)))
                .collect(),
        ),
    }
}

pub(crate) fn serialize<T: serde::Serialize>(value: &T) -> Result<HostValue, HostError> {
    serde_json::to_value(value)
        .map(json)
        .map_err(|error| HostError::new(error.to_string()))
}

/// `HostValue` → `serde_json::Value`: the inverse of `json`, for functions
/// that take structured arguments (a whole profile record, a draft).
pub fn to_json(value: &HostValue) -> serde_json::Value {
    match value {
        HostValue::Null => serde_json::Value::Null,
        HostValue::Bool(v) => serde_json::Value::Bool(*v),
        // Script numbers arrive as f64, but typed drafts declare ints — an
        // integral double must round-trip as a JSON integer or serde rejects
        // `0.0` for `u16` fields.
        HostValue::Number(v) => {
            if v.fract() == 0.0 && *v >= i64::MIN as f64 && *v <= i64::MAX as f64 {
                serde_json::json!(*v as i64)
            } else {
                serde_json::json!(v)
            }
        }
        HostValue::Str(v) => serde_json::Value::String(v.clone()),
        HostValue::Array(v) => serde_json::Value::Array(v.iter().map(to_json).collect()),
        HostValue::Object(v) => serde_json::Value::Object(
            v.iter()
                .map(|(key, value)| (key.clone(), to_json(value)))
                .collect(),
        ),
    }
}

/// Hotkey, log retention, and the paths Settings shows. Device-wide settings:
/// `device_settings` first, then the database if it is open; neither answers
/// the defaults. This must not fail the boot read, and opens no database.
fn computer_snapshot() -> (Option<String>, u32) {
    let hotkey = device_setting(GLOBAL_HOTKEY_SETTING).filter(|value| !value.trim().is_empty());
    let retention = bir_core::log_files::parse_retention(
        device_setting(bir_core::log_files::RETENTION_SETTING).as_deref(),
    );
    (hotkey, retention)
}

/// Chords the Settings picker offers. The same combo language as
/// [`crate::hotkey_combo::is_registrable`]: explicit modifiers, not a bare key.
fn hotkey_presets() -> Vec<HostValue> {
    let (stored_prefix, label_prefix) = if cfg!(target_os = "macos") {
        ("control+alt", "Ctrl+Option")
    } else {
        ("super+shift", "Super+Shift")
    };
    ["E", "B", "H", "F12"]
        .into_iter()
        .map(|key| {
            HostValue::from(
                HostObject::new()
                    .field("value", format!("{stored_prefix}+{key}"))
                    .field("label", format!("{label_prefix}+{key}")),
            )
        })
        .collect()
}

fn system_info() -> HostResult {
    let (hotkey, retention) = computer_snapshot();
    let choices = bir_core::log_files::RETENTION_CHOICES
        .iter()
        .map(|days| HostValue::from(i64::from(*days)))
        .collect::<Vec<_>>();
    Ok(HostObject::new()
        .field("os", std::env::consts::OS)
        .field("arch", std::env::consts::ARCH)
        .field("app_version", env!("CARGO_PKG_VERSION"))
        .field(
            "database_path",
            db::app_database_path().display().to_string(),
        )
        .field(
            "data_dir",
            bir_core::platform::data_dir().display().to_string(),
        )
        .field(
            "logs_dir",
            bir_core::log_files::log_dir().display().to_string(),
        )
        .field(
            "global_hotkey",
            hotkey.map_or(HostValue::Null, HostValue::Str),
        )
        .field("hotkey_presets", HostValue::Array(hotkey_presets()))
        .field("log_retention_days", i64::from(retention))
        .field("log_retention_choices", HostValue::Array(choices))
        .field("runtime", "gpui-shell")
        .into())
}

/// Store the global show chord the tray already polls, or clear it.
/// An unknown key is refused and the stored chord is left as it was.
fn set_global_hotkey(arguments: &gpui_shell::HostArguments) -> HostResult {
    let combo = arguments.string(0)?.trim().to_string();
    if !combo.is_empty() && !crate::hooks::hooks().global_hotkey_registrable(&combo) {
        return Err(HostError::new(crate::hotkey_combo::NOT_REGISTRABLE));
    }
    set_device_setting(GLOBAL_HOTKEY_SETTING, &combo)?;
    Ok(HostValue::Null)
}

/// How many days of `ebirforms.*.log` to keep. Out of range is refused.
fn set_log_retention(arguments: &gpui_shell::HostArguments) -> HostResult {
    let days = arguments.integer(0)?;
    if !(i64::from(bir_core::log_files::MIN_RETENTION_DAYS)
        ..=i64::from(bir_core::log_files::MAX_RETENTION_DAYS))
        .contains(&days)
    {
        return Err(HostError::new(format!(
            "Log retention must be between {} and {} days.",
            bir_core::log_files::MIN_RETENTION_DAYS,
            bir_core::log_files::MAX_RETENTION_DAYS
        )));
    }
    set_device_setting(bir_core::log_files::RETENTION_SETTING, &days.to_string())?;
    let days = bir_core::log_files::parse_retention(
        device_setting(bir_core::log_files::RETENTION_SETTING).as_deref(),
    );
    bir_core::log_files::remember_retention(days);
    let _ = bir_core::log_files::maintain(&bir_core::log_files::log_dir(), days);
    Ok(HostValue::Null)
}

fn update_status() -> HostResult {
    let status = crate::hooks::hooks().update_status();
    let version = match status.version {
        Some(version) => HostValue::from(version),
        None => HostValue::Null,
    };
    let message = match status.message {
        Some(message) => HostValue::from(message),
        None => HostValue::Null,
    };
    Ok(HostObject::new()
        .field("phase", status.phase)
        .field("version", version)
        .field("message", message)
        .field("auto_download", status.auto_download)
        .field("current_version", status.current_version)
        .into())
}

fn install_update() -> HostResult {
    crate::hooks::hooks().install_update();
    Ok(HostValue::Null)
}

fn dismiss_update() -> HostResult {
    crate::hooks::hooks().dismiss_update();
    Ok(HostValue::Null)
}

fn check_for_updates() -> HostResult {
    crate::hooks::hooks().check_for_updates();
    Ok(HostValue::Null)
}

fn set_auto_update_download(arguments: &gpui_shell::HostArguments) -> HostResult {
    let enabled = arguments.boolean(0)?;
    set_device_setting(
        crate::hooks::AUTO_DOWNLOAD_SETTING,
        if enabled { "1" } else { "0" },
    )?;
    crate::hooks::hooks().set_auto_update_download(enabled);
    Ok(HostValue::Null)
}

fn list_profiles() -> HostResult {
    with_database(|db| {
        let profiles = db
            .list_profiles()
            .map_err(|error| HostError::new(error.to_string()))?;
        let mut rows = Vec::with_capacity(profiles.len());
        for profile in &profiles {
            let tin = profile.tin.full();
            if !client_scope_allows_tin(&tin)? {
                continue;
            }
            rows.push(
                HostObject::new()
                    .field("id", profile.id.unwrap_or_default())
                    .field("tin", tin)
                    .field("full_name", profile.full_name.as_str())
                    .field("rdo_code", profile.rdo_code.as_str())
                    .field("email", profile.email.as_str())
                    .field("taxpayer_type", format!("{:?}", profile.taxpayer_type))
                    .field("is_vat_registered", profile.is_vat_registered)
                    .field("is_archived", profile.is_archived)
                    .field("default_form_type", profile.default_form_type.as_str())
                    .field(
                        "applicable_forms",
                        profile
                            .applicable_forms()
                            .into_iter()
                            .map(HostValue::Str)
                            .collect::<Vec<_>>(),
                    ),
            );
        }
        Ok(HostValue::Array(
            rows.into_iter().map(HostValue::from).collect(),
        ))
    })
}

fn forms_catalog() -> HostResult {
    let mut rows = Vec::with_capacity(FORM_REGISTRY.len());
    for form in FORM_REGISTRY {
        rows.push(HostValue::from(
            HostObject::new()
                .field("code", form.code)
                .field("title", form.title)
                .field("category", form.category)
                .field("frequency", format!("{:?}", form.frequency))
                .field("requires_employees", form.requires_employees)
                .field("is_deprecated", form.is_deprecated),
        ));
    }
    Ok(HostValue::Array(rows))
}

/// The only settings the page may use through `get_setting`, `set_setting`
/// and `delete_setting`: its theme toggle's (`THEME_PREF_KEY`,
/// `nsh/shell/theme.ts`). Every other setting is host state, such as the
/// access mode, the admin's TIN root, PIN hash and authenticator secret, the
/// recovery key's hash, and the welcome's keyed hashes of the accounts
/// welcomed on this device (`bir_core::welcome`, accounts-and-lock W3: the
/// page asks `welcome_first_time` and never reads which accounts use this
/// device); host code reads and writes those through `Database` or the
/// device store directly.
const PAGE_SETTING_KEYS: [&str; 1] = ["theme_preference"];

/// The key a page setting verb names, when it is in [`PAGE_SETTING_KEYS`].
/// Any other key is refused before the database is opened, with an error
/// that names the key and nothing stored under it.
fn page_setting_key(arguments: &gpui_shell::HostArguments) -> Result<String, HostError> {
    let key = arguments.string(0)?;
    if PAGE_SETTING_KEYS.contains(&key) {
        Ok(key.to_owned())
    } else {
        Err(HostError::new(format!(
            "setting `{key}` is not available to the page"
        )))
    }
}

/// The page's settings are device-wide (the theme, accounts-and-lock §A.2):
/// `device_settings` first, then the same key in the open database (O1).
fn get_setting(arguments: &gpui_shell::HostArguments) -> HostResult {
    let key = page_setting_key(arguments)?;
    if let Some(value) = bir_core::rooms::device_setting(&key) {
        crate::account_gate::ensure_unlocked()?;
        return Ok(HostValue::from(value));
    }
    with_database(|db| {
        db.get_setting(&key)
            .map(HostValue::from)
            .map_err(|error| HostError::new(error.to_string()))
    })
}

/// Written to `device_settings` (accounts-and-lock A1).
fn set_setting(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let key = page_setting_key(arguments)?;
    let value = arguments.string(1)?.to_owned();
    set_device_setting(&key, &value)?;
    Ok(HostValue::Null)
}

// ---------- S2: auth + profile management ----------

fn get_profile_by_tin(
    db: &Database,
    tin: &str,
) -> Result<bir_core::profile::TaxpayerProfile, HostError> {
    db.get_profile_by_tin(tin)
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new(format!("no taxpayer profile with TIN {tin}")))
}

/// A profile as the page receives it: the record without the credential
/// keys (removed, not sent as null), built by bir-core's
/// `TaxpayerProfile::record_without_credentials`, which keeps the values out
/// of the profile while the record is built.
///
/// A profile's host-only credential fields (bir-core's `PROFILE_CREDENTIAL_KEYS`) are
/// host state: the page can neither read them nor set or clear them through
/// the profile verbs. Each keeps its own host writer instead: the inbox
/// verbs (`set_inbox_app_password`, the Google grant's persist and
/// disconnect) for the app password and the tokens; the authenticator verbs
/// (`set_taxpayer_totp`, `set_profile_totp`, `set_admin_totp`) for a TOTP
/// secret; and the PIN verbs (`set_taxpayer_pin`, `set_profile_pin`,
/// `set_admin_pin`, `setup_helpdesk`, `change_to_helpdesk`) for a PIN. The
/// authenticator and PIN verbs store theirs on the taxpayer (the help desk
/// admin's in settings), never on a profile. A TOTP secret or PIN hash still
/// on a profile row moves onto its taxpayer at the next launch when the
/// taxpayer has none (bir-core's `migrate_v22_taxpayer_credentials`), so one
/// the page could set would become the taxpayer's.
fn redacted_profile(mut profile: bir_core::profile::TaxpayerProfile) -> HostResult {
    profile
        .record_without_credentials()
        .map(json)
        .map_err(db_error)
}

/// `save_profile` never stores a client's credentials, as
/// [`keep_stored_trigger_flag`] never stores a client's trigger fields: all
/// five are taken from the stored row the save writes, or cleared when there
/// is none. So a page round trip of a redacted profile keeps a stored
/// password or PIN hash, and no TOTP secret or PIN hash from the page
/// reaches a row the next launch would move onto the taxpayer. The row is
/// found the way [`Database::save_profile`] finds it: the one with the
/// client's `id` (a TIN change re-keys that row), else the one with the
/// client's TIN.
fn keep_stored_credentials(
    db: &Database,
    profile: &mut bir_core::profile::TaxpayerProfile,
) -> Result<(), HostError> {
    let by_tin = db
        .get_profile_by_tin(&profile.tin.full())
        .map_err(db_error)?;
    let mut stored = match profile.id {
        // bir-core looks rows up by TIN only, so the list is read just when
        // the id is not the row with this TIN (a TIN change).
        Some(id) if !by_tin.as_ref().is_some_and(|row| row.id == Some(id)) => db
            .list_profiles()
            .map_err(db_error)?
            .into_iter()
            .find(|row| row.id == Some(id))
            .or(by_tin),
        _ => by_tin,
    };
    let credentials = stored
        .as_mut()
        .map(bir_core::profile::TaxpayerProfile::take_credentials)
        .unwrap_or_default();
    profile.put_credentials(credentials);
    Ok(())
}

/// The stored profile for `tin`, without its credentials.
fn profile_detail(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_database(|db| redacted_profile(get_profile_by_tin(db, tin)?))
}

/// Save the page's profile. Its credentials are settled from the stored row
/// ([`keep_stored_credentials`]); the answer is the saved profile without
/// them. A taxpayer client never calls it: this legacy upsert can create a
/// profile as well as edit one.
fn save_profile(arguments: &gpui_shell::HostArguments) -> HostResult {
    let mut profile: bir_core::profile::TaxpayerProfile =
        serde_json::from_value(to_json(arguments.value(0)?))
            .map_err(|error| HostError::new(format!("profile payload: {error}")))?;
    with_database(|db| {
        crate::client_session::ensure_profile_creation_allowed(db)?;
        keep_stored_credentials(db, &mut profile)?;
        db.save_profile(profile)
            .map_err(|error| HostError::new(error.to_string()))
            .and_then(redacted_profile)
    })
}

fn set_profile_archived(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let archived = arguments.boolean(1)?;
    with_database(|db| {
        if archived {
            guard_last_admin_branch(db, &tin, "archived", |profile| profile.is_archived)?;
        }
        let mut profile = get_profile_by_tin(db, &tin)?;
        profile.is_archived = archived;
        db.save_profile(profile)
            .map_err(|error| HostError::new(error.to_string()))
            .and_then(redacted_profile)
    })
}

fn delete_profile(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_database(|db| {
        guard_last_admin_branch(db, tin, "deleted", |_| false)?;
        db.delete_profile(tin)
            .map(|_| HostValue::Null)
            .map_err(|error| HostError::new(error.to_string()))
    })
}

// ---------- sign-in: one lock per taxpayer, admin by access mode ----------
//
// A PIN and an authenticator belong to the taxpayer (9-digit TIN root) and
// are stored once, on the `taxpayers` row; every branch shares them. The
// admin account depends on the access mode chosen at first launch:
// - `solo`: the admin IS the owner's taxpayer (`admin_tin_root`), so the
//   admin PIN/authenticator are that taxpayer's.
// - `helpdesk`: the admin is the reserved root `000000000`, not a taxpayer;
//   its PIN/authenticator are the `app_lock_pin_hash` / `app_totp_secret`
//   settings, and it must always keep at least one of them.
// Recovery ladder: authenticator -> recovery key -> Mac login.

const ACCESS_MODE: &str = "access_mode";
const ADMIN_TIN_ROOT: &str = "admin_tin_root";
const ADMIN_PIN_HASH: &str = "app_lock_pin_hash";
const ADMIN_TOTP_SECRET: &str = "app_totp_secret";
const RECOVERY_KEY_HASH: &str = "admin_recovery_key_hash";

const WRONG_CODE: &str =
    "That code does not match. Type the 6-digit code your authenticator app shows now.";

#[derive(Debug, Clone, PartialEq, Eq)]
enum AccessMode {
    /// The owner's own taxpayer is the admin.
    Solo(String),
    Helpdesk,
}

fn db_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

fn setting(db: &Database, key: &str) -> Result<Option<String>, HostError> {
    db.get_setting(key).map_err(db_error)
}

/// The chosen access mode; `None` on a fresh install not yet set up.
fn access_mode(db: &Database) -> Result<Option<AccessMode>, HostError> {
    Ok(match setting(db, ACCESS_MODE)?.as_deref() {
        Some("solo") => setting(db, ADMIN_TIN_ROOT)?.map(AccessMode::Solo),
        Some("helpdesk") => Some(AccessMode::Helpdesk),
        _ => None,
    })
}

fn require_access_mode(db: &Database) -> Result<AccessMode, HostError> {
    access_mode(db)?.ok_or_else(|| HostError::new("This app is not set up yet."))
}

/// The TIN root of the solo owner, whose taxpayer must never disappear.
fn solo_admin_root(db: &Database) -> Result<Option<String>, HostError> {
    Ok(match access_mode(db)? {
        Some(AccessMode::Solo(root)) => Some(root),
        _ => None,
    })
}

fn tin_root_argument(raw: &str) -> Result<String, HostError> {
    bir_core::tax_profile::parse_tin_root(raw).map_err(db_error)
}

/// A PIN argument: `null` clears, otherwise exactly 4 digits.
fn pin_argument(value: &HostValue) -> Result<Option<String>, HostError> {
    match value {
        HostValue::Null => Ok(None),
        HostValue::Str(pin) if pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(Some(pin.clone()))
        }
        _ => Err(HostError::new("A PIN is 4 digits.")),
    }
}

/// An authenticator argument pair: `null` clears; a secret needs a current
/// code from the app, checked against the new secret, so a mistyped
/// enrolment cannot lock anyone out.
fn totp_argument(
    arguments: &gpui_shell::HostArguments,
    secret_index: usize,
) -> Result<Option<String>, HostError> {
    let secret = arguments.value(secret_index)?.as_str().map(str::to_owned);
    let token = arguments
        .get(secret_index + 1)
        .and_then(HostValue::as_str)
        .unwrap_or_default();
    if let Some(secret) = &secret
        && !bir_core::crypto::validate_totp(secret, token)
    {
        return Err(HostError::new(WRONG_CODE));
    }
    Ok(secret)
}

fn taxpayer_credentials(
    db: &Database,
    tin_root: &str,
) -> Result<bir_core::tax_profile::TaxpayerCredentials, HostError> {
    db.taxpayer_credentials(tin_root).map_err(db_error)
}

enum AdminCredentialRead {
    Present(bir_core::tax_profile::TaxpayerCredentials),
    /// The mode names a solo administrator whose row is gone. That is corrupt
    /// lock state, never proof that no lock was configured.
    MissingSolo(bir_core::tax_profile::TaxProfileError),
}

fn read_admin_credentials(
    db: &Database,
    mode: &AccessMode,
) -> Result<AdminCredentialRead, HostError> {
    match mode {
        AccessMode::Solo(root) => match db.taxpayer_credentials(root) {
            Ok(credentials) => Ok(AdminCredentialRead::Present(credentials)),
            Err(error @ bir_core::tax_profile::TaxProfileError::NotFound(_)) => {
                Ok(AdminCredentialRead::MissingSolo(error))
            }
            Err(error) => Err(db_error(error)),
        },
        AccessMode::Helpdesk => Ok(AdminCredentialRead::Present(
            bir_core::tax_profile::TaxpayerCredentials {
                pin_hash: setting(db, ADMIN_PIN_HASH)?,
                totp_secret: setting(db, ADMIN_TOTP_SECRET)?,
            },
        )),
    }
}

/// The admin's PIN hash and authenticator secret under `mode`.
fn admin_credentials(
    db: &Database,
    mode: &AccessMode,
) -> Result<bir_core::tax_profile::TaxpayerCredentials, HostError> {
    match read_admin_credentials(db, mode)? {
        AdminCredentialRead::Present(credentials) => Ok(credentials),
        AdminCredentialRead::MissingSolo(error) => Err(db_error(error)),
    }
}

/// The lock page's display read: `(PIN hash, authenticator configured, corrupt solo
/// administrator row)`. The corrupt row is not a credential kind anyone can verify, but it
/// still counts as a credential for the page's locked/set choice: the display tolerates it
/// without turning it into “no lock”, and the verdict itself stays fail-closed in
/// `database_has_lock_configured`.
pub(crate) fn filing_admin_lock_kinds_for_display()
-> Result<(Option<String>, bool, bool), HostError> {
    with_lock_database(|db| match access_mode(db)? {
        Some(mode) => match read_admin_credentials(db, &mode)? {
            AdminCredentialRead::Present(credentials) => Ok((
                credentials.pin_hash,
                credentials.totp_secret.is_some(),
                false,
            )),
            AdminCredentialRead::MissingSolo(_) => Ok((None, false, true)),
        },
        None => Ok((None, false, false)),
    })
}

/// Where a PIN hash lives in the room file, for its rehash to Argon2id.
#[derive(Debug, Clone)]
enum PinStore {
    /// A client PIN: `taxpayers.pin_hash` of this TIN root (or a branch copy, cleared by the rehash).
    Taxpayer(String),
    /// A PIN kept in a setting: the help-desk admin's `app_lock_pin_hash`.
    Setting(&'static str),
}

/// A rehash to Argon2id waiting to start: `matched` is the stored value it replaces, only while it is still there.
/// Started after the try's result is committed (N4), or right after an old-form write (N3).
struct Rehash {
    store: PinStore,
    matched: String,
    pin: bir_core::pin::Zeroizing<String>,
}

fn pin_check_off_engine(
    stored: &str,
    pin: &str,
) -> Result<bir_core::pin::Check, bir_core::pin::PinError> {
    let stored = stored.to_owned();
    let pin = pin.to_owned();
    std::thread::Builder::new()
        .name("client-pin-check".into())
        .spawn(move || bir_core::pin::check(&stored, &pin))
        .map_err(|_| bir_core::pin::PinError("the PIN worker thread failed".into()))?
        .join()
        .map_err(|_| bir_core::pin::PinError("the PIN worker thread failed".into()))?
}

fn pin_hash_off_engine(pin: &str) -> Result<String, bir_core::pin::PinError> {
    let pin = pin.to_owned();
    std::thread::Builder::new()
        .name("client-pin-hash".into())
        .spawn(move || bir_core::pin::hash(&pin))
        .map_err(|_| bir_core::pin::PinError("the PIN worker thread failed".into()))?
        .join()
        .map_err(|_| bir_core::pin::PinError("the PIN worker thread failed".into()))?
}

/// A PIN of the room file (`store`) against `pin`, in either form. A match against the old SHA-256 value (or a
/// cheaper cost) gives the rehash to start once the try is committed ([`Rehash::start`]); the answer never waits
/// on it.
fn stored_pin_check(store: PinStore, stored: Option<&str>, pin: &str) -> (bool, Option<Rehash>) {
    let Some(stored) = stored else {
        return (false, None);
    };
    match pin_check_off_engine(stored, pin) {
        Ok(bir_core::pin::Check::Match { upgrade }) => (
            true,
            upgrade.then(|| Rehash {
                store,
                matched: stored.to_owned(),
                pin: bir_core::pin::Zeroizing::new(pin.to_owned()),
            }),
        ),
        Ok(bir_core::pin::Check::Miss) => (false, None),
        Err(error) => {
            tracing::warn!("a PIN is stored in no form this version reads: {error}");
            (false, None)
        }
    }
}

/// A client PIN (`taxpayers.pin_hash` of `tin_root`, or a branch copy) against `pin`; see [`stored_pin_check`].
fn client_pin_check(tin_root: &str, stored: Option<&str>, pin: &str) -> (bool, Option<Rehash>) {
    stored_pin_check(PinStore::Taxpayer(tin_root.to_owned()), stored, pin)
}

/// Start `rehash` if the try it came from matched: only after its result was committed (N4).
fn start_rehash_after(matched: bool, rehash: Option<Rehash>) {
    if let (true, Some(rehash)) = (matched, rehash) {
        rehash.start();
    }
}

#[cfg(test)]
thread_local! {
    /// The last rehash [`Rehash::start`] started on this thread, for a test to wait on.
    static LAST_REHASH: RefCell<Option<std::thread::JoinHandle<()>>> = const { RefCell::new(None) };
}

/// Wait for the rehash this thread started last, if any.
#[cfg(test)]
fn join_last_rehash() {
    if let Some(rehash) = LAST_REHASH.with(|slot| slot.borrow_mut().take()) {
        rehash.join().expect("the rehash thread ends");
    }
}

impl Rehash {
    /// The rehash (PLAN §B.1), on a thread of its own: hash the PIN with Argon2id, then store it in place of
    /// `matched` (for a client, clearing the branch copies), unless the PIN changed meanwhile. A failure is logged;
    /// the old value keeps working and its next match tries again.
    fn start(self) {
        let handle = match open_database_slot() {
            Ok(handle) => handle,
            Err(error) => {
                tracing::warn!("PIN not rehashed: {error}");
                return;
            }
        };
        let spawned = std::thread::Builder::new()
            .name("pin-rehash".into())
            .spawn(move || {
                let phc = match bir_core::pin::hash(&self.pin) {
                    Ok(phc) => phc,
                    Err(error) => return tracing::warn!("PIN not rehashed: {error}"),
                };
                let Ok(db) = bir_core::lock_timing::lock(&handle) else {
                    return tracing::warn!("PIN not rehashed: database lock poisoned");
                };
                let written = match &self.store {
                    PinStore::Taxpayer(root) => db
                        .upgrade_client_pin_hash(root, &self.matched, &phc)
                        .map_err(|error| error.to_string()),
                    PinStore::Setting(key) => db
                        .replace_setting_if(key, &self.matched, &phc)
                        .map_err(|error| error.to_string()),
                };
                if let Err(error) = written {
                    tracing::warn!("PIN not rehashed: {error}");
                }
            });
        match spawned {
            #[cfg(test)]
            Ok(rehash) => LAST_REHASH.with(|slot| *slot.borrow_mut() = Some(rehash)),
            #[cfg(not(test))]
            Ok(_) => {}
            Err(error) => tracing::warn!("PIN not rehashed: {error}"),
        }
    }
}

/// The admin's PIN under `mode`, and the rehash its match calls for. Solo: the owner taxpayer's PIN, a client PIN
/// store. Help desk: the settings PIN.
fn admin_pin_check(
    db: &Database,
    mode: &AccessMode,
    pin: &str,
) -> Result<(bool, Option<Rehash>), HostError> {
    let credentials = admin_credentials(db, mode)?;
    let store = match mode {
        AccessMode::Solo(root) => PinStore::Taxpayer(root.clone()),
        AccessMode::Helpdesk => PinStore::Setting(ADMIN_PIN_HASH),
    };
    Ok(stored_pin_check(
        store,
        credentials.pin_hash.as_deref(),
        pin,
    ))
}

fn totp_matches(secret: Option<&str>, token: &str) -> bool {
    secret.is_some_and(|secret| bir_core::crypto::validate_totp(secret, token))
}

fn generate_totp_secret(arguments: &gpui_shell::HostArguments) -> HostResult {
    let account = arguments.string(0)?;
    let secret = bir_core::crypto::generate_totp_secret(account);
    Ok(HostObject::new().field("secret", secret).into())
}

/// Deleted from `device_settings` and from the open database, so the
/// fallback cannot bring an old value back.
fn delete_setting(arguments: &gpui_shell::HostArguments) -> HostResult {
    let key = page_setting_key(arguments)?;
    ensure_not_client_scoped()?;
    with_database(|db| {
        bir_core::rooms::delete_device_setting(&key)
            .map_err(|error| HostError::new(error.to_string()))?;
        db.delete_setting(&key)
            .map(|_| HostValue::Null)
            .map_err(db_error)
    })
}

/// What the lock screen and first-launch setup read once per render.
fn auth_state() -> HostResult {
    with_lock_database(|db| {
        let mode = access_mode(db)?;
        let credentials = match &mode {
            Some(mode) => admin_credentials(db, mode)?,
            None => Default::default(),
        };
        let (mode_name, admin_root) = match &mode {
            Some(AccessMode::Solo(root)) => {
                (HostValue::from("solo"), HostValue::from(root.as_str()))
            }
            Some(AccessMode::Helpdesk) => (
                HostValue::from("helpdesk"),
                HostValue::from(bir_core::tax_profile::RESERVED_ADMIN_TIN_ROOT),
            ),
            None => (HostValue::Null, HostValue::Null),
        };
        // The owner PIN replaces every legacy administrator code (PIN and authenticator alike):
        // once one exists the verify verbs already refuse them, so the state the shell reads must
        // say they are gone — an upgraded room whose unretired rows still sit in the filing file
        // heals here, at its next unlock, with no migration. The recovery key is not a sign-in
        // code (it is the written-down owner proof) and keeps its own fact.
        let legacy_admin_retired = open_room_owner_pin_exists()?;
        Ok(HostObject::new()
            .field("setup_complete", mode.is_some())
            .field("mode", mode_name)
            .field("admin_root", admin_root)
            .field(
                "has_admin_pin",
                credentials.pin_hash.is_some() && !legacy_admin_retired,
            )
            .field(
                "has_admin_totp",
                credentials.totp_secret.is_some() && !legacy_admin_retired,
            )
            .field(
                "has_recovery_key",
                setting(db, RECOVERY_KEY_HASH)?.is_some(),
            )
            .field("mac_login_available", mac_login_available())
            .into())
    })
}

fn taxpayer_auth(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    if room_is_open()
        && !crate::account_gate::room_unlocked()
        && !open_room_has_no_lock_configured()?
    {
        return Err(HostError::new(crate::account_gate::LOCKED_MESSAGE));
    }
    with_lock_database(|db| {
        let credentials = taxpayer_credentials(db, &tin_root)?;
        Ok(HostObject::new()
            .field("has_pin", credentials.pin_hash.is_some())
            .field("has_totp", credentials.totp_secret.is_some())
            .into())
    })
}

/// Set (`pin`) or clear (`null`) a taxpayer's PIN.
fn set_taxpayer_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    ensure_client_scope_allows_tin(&tin_root)?;
    let pin = pin_argument(arguments.value(1)?)?;
    if pin.is_some() && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| write_taxpayer_pin(db, &tin_root, pin.as_deref()))
}

/// A branch TIN normalized to its exact stored form: fourteen ASCII digits, no separators.
fn client_profile_tin_argument(raw: &str) -> Result<String, HostError> {
    let tin: String = raw.chars().filter(|ch| !matches!(ch, '-' | ' ')).collect();
    if tin.len() == 14 && tin.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(tin)
    } else {
        Err(HostError::new("A tax profile's TIN is exactly 14 digits."))
    }
}

/// Set, change or clear one client tax profile's PIN. The owner's PIN is an argument of the same
/// call and is checked under the owner lock's persisted limit on the PIN worker; no proof state is
/// kept. True means the write committed; false means only that the owner PIN did not match.
fn set_client_pin(
    arguments: &gpui_shell::HostArguments,
) -> Result<gpui_shell::host_modules::HostFuture, HostError> {
    crate::account_gate::ensure_unlocked()?;
    let tin = client_profile_tin_argument(arguments.string(0)?)?;
    let pin = pin_argument(arguments.value(1)?)?;
    let owner_pin = arguments.string(2)?;
    if !bir_core::owner_lock::is_pin(owner_pin) {
        return Err(HostError::new("A PIN is 4 digits."));
    }
    if pin.as_deref() == Some(owner_pin) {
        return Err(HostError::new(
            "A client PIN cannot be the same as the owner PIN.",
        ));
    }
    if crate::session::snapshot().phase_kind != crate::session::PhaseKind::Open {
        return Err(HostError::new(
            "Wait until this account has finished opening before changing a client PIN.",
        ));
    }
    if crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some() {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    if crate::owner_lock_module::owner_pin_reset_proof_waiting_for_open_room() {
        return Err(HostError::new(
            "Finish the owner PIN reset before changing a client PIN.",
        ));
    }
    if crate::account_gate::client_scope()?.is_some() {
        return Err(HostError::new(crate::client_scope::CLIENT_WRITE_REFUSED));
    }
    let Some(room) = bir_core::db::open_room_id() else {
        return Err(HostError::new("This account's room is not set up yet."));
    };
    let store = bir_core::rooms::device_store_here();
    let owner_lock = bir_core::owner_lock::owner_lock(&store, &room)
        .map_err(|error| HostError::new(error.to_string()))?;
    if owner_lock.and_then(|lock| lock.pin_phc).is_none() {
        return Err(HostError::new(
            "No PIN is set for this account on this device.",
        ));
    }
    let owner_pin = bir_core::pin::Zeroizing::new(owner_pin.to_owned());
    let locks_then = crate::account_gate::room_lock_generation();
    crate::owner_lock_module::off_the_engine(move || {
        let root = with_database(|db| {
            if crate::client_session::client_session_active(db) {
                return Err(HostError::new(crate::client_scope::CLIENT_WRITE_REFUSED));
            }
            if !crate::client_handoff_module::client_handoff_enabled(db)? {
                return Err(HostError::new(
                    "Turn client sign-in on before setting a client PIN.",
                ));
            }
            let profile = get_profile_by_tin(db, &tin)?;
            let root = tin_root_chars(&profile.tin.full().to_string())
                .ok_or_else(|| HostError::new("The profile's TIN is not valid."))?;
            bir_core::tax_profile::reject_reserved_tin_root(&root).map_err(db_error)?;
            if solo_admin_root(db)?.as_deref() == Some(root.as_str()) {
                return Err(HostError::new(
                    "This taxpayer is the owner account; the owner PIN is the device lock.",
                ));
            }
            taxpayer_credentials(db, &root)?;
            Ok::<String, HostError>(root)
        })?;
        let attempt = bir_core::owner_lock::verify_owner_pin(
            &store,
            &room,
            &owner_pin,
            &bir_core::boot_clock::read(),
        )
        .map_err(|error| HostError::new(error.to_string()))?;
        if !crate::auth_limiter::answer(attempt)? {
            return Ok(HostValue::Bool(false));
        }
        let hash = pin
            .as_deref()
            .map(pin_hash_off_engine)
            .transpose()
            .map_err(|error| HostError::new(error.to_string()))?;
        let key = bir_core::owner_lock::AttemptKey::client(Some(&room), &root);
        with_database(|db| {
            db.write_client_pin_hash_for_profile(&tin, hash.as_deref(), || {
                crate::account_gate::room_lock_generation() == locks_then
                    && crate::session::snapshot().phase_kind == crate::session::PhaseKind::Open
                    && !crate::owner_lock_module::owner_pin_reset_proof_waiting_for_open_room()
                    && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_none()
            })
            .map_err(db_error)?;
            store
                .with(true, |store| store.clear_attempts(&key))
                .map_err(|error| HostError::new(error.to_string()))?;
            Ok(HostValue::Bool(true))
        })
    })
}

/// A PIN written from B1 on is Argon2id before it is stored: the old fixed-salt form is only ever read.
fn write_taxpayer_pin(db: &Database, tin_root: &str, pin: Option<&str>) -> HostResult {
    let hash = pin
        .map(pin_hash_off_engine)
        .transpose()
        .map_err(|error| HostError::new(error.to_string()))?;
    db.set_taxpayer_pin_hash(tin_root, hash.as_deref())
        .map_err(db_error)?;
    Ok(HostValue::Null)
}

/// The help-desk admin PIN in its setting, Argon2id before it is stored like [`write_taxpayer_pin`].
fn write_admin_setting_pin(db: &Database, pin: &str) -> Result<(), HostError> {
    let hash = pin_hash_off_engine(pin).map_err(|error| HostError::new(error.to_string()))?;
    db.set_setting(ADMIN_PIN_HASH, &hash).map_err(db_error)?;
    Ok(())
}

/// Set (with a current code) or clear (`null`) a taxpayer's authenticator.
fn set_taxpayer_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    ensure_client_scope_allows_tin(&tin_root)?;
    let secret = totp_argument(arguments, 1)?;
    if secret.is_some()
        && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| {
        db.set_taxpayer_totp_secret(&tin_root, secret.as_deref())
            .map(|_| HostValue::Null)
            .map_err(db_error)
    })
}

fn verify_taxpayer_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    ensure_client_scope_allows_tin(&tin_root)?;
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let pin = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let mut rehash = None;
    let ok = auth_limiter::guarded_client(&tin_root, || {
        with_lock_database(|db| {
            let credentials = taxpayer_credentials(db, &tin_root)?;
            if retired_solo_admin_pin(db, &tin_root)? {
                return Ok(false);
            }
            let (matched, upgrade) =
                client_pin_check(&tin_root, credentials.pin_hash.as_deref(), pin);
            rehash = upgrade;
            Ok(matched)
        })
    })?;
    start_rehash_after(ok, rehash);
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

fn verify_taxpayer_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    ensure_client_scope_allows_tin(&tin_root)?;
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let token = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let ok = auth_limiter::guarded_client(&tin_root, || {
        with_lock_database(|db| {
            let credentials = taxpayer_credentials(db, &tin_root)?;
            let matched = totp_matches(credentials.totp_secret.as_deref(), token);
            Ok(matched)
        })
    })?;
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

/// A taxpayer PIN sign-in: the same check as [`verify_taxpayer_pin`], with the
/// host writing the sign-in record only when that credential matches.
fn sign_in_taxpayer_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    let pin = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let mut rehash = None;
    let ok = auth_limiter::guarded_client(&tin_root, || {
        with_lock_database(|db| {
            let credentials = taxpayer_credentials(db, &tin_root)?;
            if retired_solo_admin_pin(db, &tin_root)? {
                return Ok(false);
            }
            let (matched, upgrade) =
                client_pin_check(&tin_root, credentials.pin_hash.as_deref(), pin);
            rehash = upgrade;
            if matched {
                if !client_sign_in_write_is_current(locks_then) {
                    return Ok(false);
                }
                crate::client_session::record_taxpayer_sign_in(db, &tin_root)?;
            }
            Ok(matched)
        })
    })?;
    start_rehash_after(ok, rehash);
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

/// A taxpayer authenticator sign-in: the same check as
/// [`verify_taxpayer_totp`], with the host writing the sign-in record only
/// when that code matches.
fn sign_in_taxpayer_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    let token = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let ok = auth_limiter::guarded_client(&tin_root, || {
        with_lock_database(|db| {
            let credentials = taxpayer_credentials(db, &tin_root)?;
            if retired_solo_admin_pin(db, &tin_root)? {
                return Ok(false);
            }
            let matched = totp_matches(credentials.totp_secret.as_deref(), token);
            if matched {
                if !client_sign_in_write_is_current(locks_then) {
                    return Ok(false);
                }
                crate::client_session::record_taxpayer_sign_in(db, &tin_root)?;
            }
            Ok(matched)
        })
    })?;
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

/// The admin's PIN opens one taxpayer client: check the admin credential and
/// write that taxpayer's sign-in record in the same host decision.
fn open_taxpayer_with_admin_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_owner_proof_allowed()?;
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    let pin = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let mut rehash = None;
    let ok = auth_limiter::guarded_admin(|| {
        with_database(|db| {
            taxpayer_credentials(db, &tin_root)?;
            Ok(match access_mode(db)? {
                Some(mode) => {
                    if open_room_owner_pin_exists()? {
                        return Ok(false);
                    }
                    let (matched, upgrade) = admin_pin_check(db, &mode, pin)?;
                    rehash = upgrade;
                    if matched {
                        if !client_sign_in_write_is_current(locks_then) {
                            return Ok(false);
                        }
                        crate::client_session::record_taxpayer_sign_in(db, &tin_root)?;
                    }
                    matched
                }
                None => false,
            })
        })
    })?;
    start_rehash_after(ok, rehash);
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

/// The admin's authenticator code opens one taxpayer client: the same host
/// decision as [`open_taxpayer_with_admin_pin`].
fn open_taxpayer_with_admin_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_owner_proof_allowed()?;
    let tin_root = tin_root_argument(arguments.string(0)?)?;
    let token = arguments.string(1)?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let locked_before = !crate::account_gate::room_unlocked();
    let ok = auth_limiter::guarded_admin(|| {
        with_database(|db| {
            taxpayer_credentials(db, &tin_root)?;
            Ok(match access_mode(db)? {
                Some(mode) => {
                    if open_room_owner_pin_exists()? {
                        return Ok(false);
                    }
                    let matched =
                        totp_matches(admin_credentials(db, &mode)?.totp_secret.as_deref(), token);
                    if matched {
                        if !client_sign_in_write_is_current(locks_then) {
                            return Ok(false);
                        }
                        crate::client_session::record_taxpayer_sign_in(db, &tin_root)?;
                    }
                    matched
                }
                None => false,
            })
        })
    })?;
    if ok && locked_before {
        let _ = crate::account_gate::unlock_room(
            locks_then,
            crate::account_gate::UnlockSubject::Client(tin_root.clone()),
        )?;
    }
    Ok(HostValue::Bool(ok))
}

/// Legacy per-branch entry point: a branch TIN's PIN is its taxpayer's.
fn set_profile_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    ensure_client_scope_allows_tin(&tin)?;
    let pin = pin_argument(arguments.value(1)?)?;
    if pin.is_some() && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| {
        let root = tin_root_chars(&get_profile_by_tin(db, &tin)?.tin.full().to_string())
            .ok_or_else(|| HostError::new("The profile's TIN is not valid."))?;
        write_taxpayer_pin(db, &root, pin.as_deref())
    })
}

/// Legacy per-branch entry point: a branch TIN's authenticator is its
/// taxpayer's. Setting needs a current code; `null` clears.
fn set_profile_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    ensure_client_scope_allows_tin(&tin)?;
    let secret = totp_argument(arguments, 1)?;
    if secret.is_some()
        && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| {
        let root = tin_root_chars(&get_profile_by_tin(db, &tin)?.tin.full().to_string())
            .ok_or_else(|| HostError::new("The profile's TIN is not valid."))?;
        db.set_taxpayer_totp_secret(&root, secret.as_deref())
            .map(|_| HostValue::Null)
            .map_err(db_error)
    })
}

fn verify_admin_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_owner_proof_allowed()?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let pin = arguments.string(0)?;
    let mut rehash = None;
    let ok = auth_limiter::guarded_admin(|| {
        with_lock_database(|db| {
            Ok(match access_mode(db)? {
                Some(mode) => {
                    if open_room_owner_pin_exists()? {
                        false
                    } else {
                        let (matched, upgrade) = admin_pin_check(db, &mode, pin)?;
                        rehash = upgrade;
                        if matched {
                            crate::client_session::clear_taxpayer_sign_in(db)?;
                        }
                        matched
                    }
                }
                None => false,
            })
        })
    })?;
    start_rehash_after(ok, rehash);
    let unlocked = ok
        && crate::account_gate::unlock_room(locks_then, crate::account_gate::UnlockSubject::Owner)?;
    Ok(HostValue::Bool(unlocked))
}

#[cfg(test)]
thread_local! {
    static LOCK_AFTER_ADMIN_TOTP_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn verify_admin_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_owner_proof_allowed()?;
    if client_credential_entry_blocked() {
        return Ok(HostValue::Bool(false));
    }
    let locks_then = crate::account_gate::room_lock_generation();
    let token = arguments.string(0)?;
    let ok = auth_limiter::guarded_admin(|| {
        with_lock_database(|db| {
            Ok(match access_mode(db)? {
                Some(mode) => {
                    if open_room_owner_pin_exists()? {
                        false
                    } else {
                        let matched = totp_matches(
                            admin_credentials(db, &mode)?.totp_secret.as_deref(),
                            token,
                        );
                        if matched {
                            crate::client_session::clear_taxpayer_sign_in(db)?;
                        }
                        matched
                    }
                }
                None => false,
            })
        })
    })?;
    #[cfg(test)]
    if ok && LOCK_AFTER_ADMIN_TOTP_CHECK.with(|lock| lock.get()) {
        crate::account_gate::lock_room_unlocked();
    }
    let unlocked = ok
        && crate::account_gate::unlock_room(locks_then, crate::account_gate::UnlockSubject::Owner)?;
    Ok(HostValue::Bool(unlocked))
}

const KEEP_ONE_WAY_IN: &str = "The admin must keep at least one way to sign in. Set up the other one (PIN or authenticator) before removing this one.";

/// Set or clear the admin PIN. Solo: the owner taxpayer's PIN (clearing is
/// allowed). Help desk: the settings PIN, refused to clear without an
/// authenticator. Only the hash is stored; the script never sees it.
fn set_admin_pin(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let pin = pin_argument(arguments.value(0)?)?;
    if pin.is_some() && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| match require_access_mode(db)? {
        AccessMode::Solo(root) => write_taxpayer_pin(db, &root, pin.as_deref()),
        AccessMode::Helpdesk => match pin {
            Some(pin) => write_admin_setting_pin(db, &pin).map(|_| HostValue::Null),
            None => {
                if setting(db, ADMIN_TOTP_SECRET)?.is_none() {
                    return Err(HostError::new(KEEP_ONE_WAY_IN));
                }
                db.delete_setting(ADMIN_PIN_HASH)
                    .map(|_| HostValue::Null)
                    .map_err(db_error)
            }
        },
    })
}

/// Set (with a current code) or clear the admin authenticator, mode-aware
/// like [`set_admin_pin`].
fn set_admin_totp(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let secret = totp_argument(arguments, 0)?;
    if secret.is_some()
        && crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some()
    {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| match require_access_mode(db)? {
        AccessMode::Solo(root) => db
            .set_taxpayer_totp_secret(&root, secret.as_deref())
            .map(|_| HostValue::Null)
            .map_err(db_error),
        AccessMode::Helpdesk => match secret {
            Some(secret) => db.set_setting(ADMIN_TOTP_SECRET, &secret),
            None => {
                if setting(db, ADMIN_PIN_HASH)?.is_none() {
                    return Err(HostError::new(KEEP_ONE_WAY_IN));
                }
                db.delete_setting(ADMIN_TOTP_SECRET)
            }
        }
        .map(|_| HostValue::Null)
        .map_err(db_error),
    })
}

const ALREADY_SET_UP: &str = "This app is already set up.";

/// First launch, "Just me or my business": the taxpayer the script just
/// created is the owner and the admin.
fn setup_solo(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let root = tin_root_argument(arguments.string(0)?)?;
    with_database(|db| {
        if setting(db, ACCESS_MODE)?.is_some() {
            return Err(HostError::new(ALREADY_SET_UP));
        }
        bir_core::tax_profile::reject_reserved_tin_root(&root).map_err(db_error)?;
        if db.get_taxpayer(&root).map_err(db_error)?.is_none() {
            return Err(HostError::new(format!("No taxpayer with TIN {root}")));
        }
        db.set_setting(ADMIN_TIN_ROOT, &root).map_err(db_error)?;
        db.set_setting(ACCESS_MODE, "solo").map_err(db_error)?;
        crate::client_handoff_module::write_client_handoff_at_setup(db, false)?;
        Ok(HostValue::Null)
    })
}

/// First launch, "I help other taxpayers": admin PIN plus a recovery key.
fn setup_helpdesk(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let pin =
        pin_argument(arguments.value(0)?)?.ok_or_else(|| HostError::new("A PIN is 4 digits."))?;
    with_database(|db| {
        if setting(db, ACCESS_MODE)?.is_some() {
            return Err(HostError::new(ALREADY_SET_UP));
        }
        write_admin_setting_pin(db, &pin)?;
        db.set_setting(ACCESS_MODE, "helpdesk").map_err(db_error)?;
        crate::client_handoff_module::write_client_handoff_at_setup(db, true)?;
        db.delete_setting(ADMIN_TIN_ROOT).map_err(db_error)?;
        store_new_recovery_key(db)
    })
}

// ---------- change mode / owner (admin only, after first launch) ----------
//
// Settings › Computer setup. Each change re-checks the current admin's PIN
// or authenticator code here, never trusting the script, refuses a change
// that would leave nobody able to sign in as admin, and replaces the
// recovery key so the previous admin's key stops working.

const NOT_THE_ADMIN: &str =
    "That PIN or code is not the admin's. Type the current admin PIN or authenticator code.";

/// The current admin's PIN (`pin`) or authenticator code (`code`), checked
/// against the stored credentials of `mode`. Wrong tries count against the
/// admin's sign-in backoff, so this is no way around it.
fn confirm_admin(
    db: &Database,
    mode: &AccessMode,
    pin: Option<&str>,
    code: Option<&str>,
) -> Result<(), HostError> {
    let mut rehash = None;
    let matched = auth_limiter::guarded_admin(|| {
        let credentials = admin_credentials(db, mode)?;
        let by_pin = match pin {
            Some(pin) => {
                let (matched, upgrade) = admin_pin_check(db, mode, pin)?;
                rehash = upgrade;
                matched
            }
            None => false,
        };
        let by_code =
            code.is_some_and(|code| totp_matches(credentials.totp_secret.as_deref(), code));
        Ok(by_pin || by_code)
    })?;
    start_rehash_after(matched, rehash);
    if matched {
        Ok(())
    } else {
        Err(HostError::new(NOT_THE_ADMIN))
    }
}

/// `null` or a non-empty string.
fn optional_text(arguments: &gpui_shell::HostArguments, index: usize) -> Option<String> {
    arguments
        .get(index)
        .and_then(HostValue::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// A taxpayer that can become the owner: exists, not the reserved root,
/// has a branch that is not archived, and has a PIN or authenticator so
/// someone can sign in as admin afterwards.
fn check_new_owner(db: &Database, root: &str) -> Result<(), HostError> {
    bir_core::tax_profile::reject_reserved_tin_root(root).map_err(db_error)?;
    let Some(taxpayer) = db.get_taxpayer(root).map_err(db_error)? else {
        return Err(HostError::new(format!("No taxpayer with TIN {root}")));
    };
    let mut active = false;
    for branch in &taxpayer.branches {
        if let Some(profile) = db.get_profile_by_tin(&branch.tin).map_err(db_error)?
            && !profile.is_archived
        {
            active = true;
            break;
        }
    }
    if !active {
        return Err(HostError::new(
            "This taxpayer is archived. Unarchive it before making it the owner.",
        ));
    }
    let credentials = taxpayer_credentials(db, root)?;
    if credentials.pin_hash.is_none() && credentials.totp_secret.is_none() {
        return Err(HostError::new(
            "This taxpayer has no PIN or authenticator yet. Set one for them first, so the new owner can sign in as admin.",
        ));
    }
    Ok(())
}

/// Make `tin_root` the owner (solo mode), from solo or from help desk.
/// Arguments: `tin_root`, then the current admin's `pin` and `code` (either
/// may be `null`). Help desk's admin PIN and authenticator are removed.
/// Answers a new recovery key.
fn change_owner(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let root = tin_root_argument(arguments.string(0)?)?;
    let pin = optional_text(arguments, 1);
    let code = optional_text(arguments, 2);
    if crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some() {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| {
        let mode = require_access_mode(db)?;
        confirm_admin(db, &mode, pin.as_deref(), code.as_deref())?;
        if mode == AccessMode::Solo(root.clone()) {
            return Err(HostError::new("This taxpayer is already the owner."));
        }
        check_new_owner(db, &root)?;
        // Owner first, then the mode: a failure in between leaves a working
        // setup either way.
        db.set_setting(ADMIN_TIN_ROOT, &root).map_err(db_error)?;
        db.set_setting(ACCESS_MODE, "solo").map_err(db_error)?;
        db.delete_setting(ADMIN_PIN_HASH).map_err(db_error)?;
        db.delete_setting(ADMIN_TOTP_SECRET).map_err(db_error)?;
        store_new_recovery_key(db)
    })
}

/// Switch from solo to help desk. Arguments: the current admin's `pin` and
/// `code` (either may be `null`), then the new admin PIN. The former owner
/// stays an ordinary taxpayer with their own PIN. Answers a new recovery
/// key.
fn change_to_helpdesk(arguments: &gpui_shell::HostArguments) -> HostResult {
    ensure_not_client_scoped()?;
    let pin = optional_text(arguments, 0);
    let code = optional_text(arguments, 1);
    let new_pin =
        pin_argument(arguments.value(2)?)?.ok_or_else(|| HostError::new("A PIN is 4 digits."))?;
    if crate::owner_lock_module::first_pin_proof_required_for_open_room().is_some() {
        return Err(HostError::new("Set the owner PIN for this device first."));
    }
    with_database(|db| {
        let mode = require_access_mode(db)?;
        if mode == AccessMode::Helpdesk {
            return Err(HostError::new(
                "This computer is already set up for a help desk.",
            ));
        }
        confirm_admin(db, &mode, pin.as_deref(), code.as_deref())?;
        // The admin PIN first, then the mode: a failure in between leaves a
        // working solo setup.
        write_admin_setting_pin(db, &new_pin)?;
        db.delete_setting(ADMIN_TOTP_SECRET).map_err(db_error)?;
        db.set_setting(ACCESS_MODE, "helpdesk").map_err(db_error)?;
        db.delete_setting(ADMIN_TIN_ROOT).map_err(db_error)?;
        store_new_recovery_key(db)
    })
}

/// A fresh recovery key replaces any earlier one; only its hash is kept.
fn store_new_recovery_key(db: &Database) -> HostResult {
    let key = bir_core::crypto::generate_recovery_key();
    db.set_setting(
        RECOVERY_KEY_HASH,
        &bir_core::crypto::hash_recovery_key(&key),
    )
    .map_err(db_error)?;
    Ok(HostObject::new().field("recovery_key", key).into())
}

fn create_recovery_key() -> HostResult {
    ensure_not_client_scoped()?;
    with_database(|db| {
        require_access_mode(db)?;
        store_new_recovery_key(db)
    })
}

#[cfg(test)]
thread_local! {
    static LOCK_AFTER_RECOVERY_KEY_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MAC_LOGIN_TEST_MATCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LOCK_AFTER_MAC_LOGIN_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Single use: a match answers true and forgets the key. Case, dashes and
/// spaces do not matter.
fn use_recovery_key(arguments: &gpui_shell::HostArguments) -> HostResult {
    let locks_then = crate::account_gate::room_lock_generation();
    let typed = bir_core::crypto::hash_recovery_key(arguments.string(0)?);
    let matches = auth_limiter::guarded(auth_limiter::RECOVERY_KEY, || {
        with_lock_database(|db| {
            Ok(setting(db, RECOVERY_KEY_HASH)?.is_some_and(|stored| stored == typed))
        })
    })?;
    #[cfg(test)]
    if matches && LOCK_AFTER_RECOVERY_KEY_CHECK.with(|lock| lock.get()) {
        crate::account_gate::lock_room_unlocked();
    }
    if matches
        && let Some(room) = crate::owner_lock_module::first_pin_proof_required_for_open_room()
    {
        // Deliberately proof-only here: the stored key is neither consumed nor rotated, exactly as the
        // batch tree treats it after the legacy claim. The first PIN changes no recovery-key state.
        crate::owner_lock_module::prove_first_pin_outside_client_session(&room)?;
        return Ok(HostValue::Bool(true));
    }
    let unlocked = matches
        && crate::account_gate::unlock_room(locks_then, crate::account_gate::UnlockSubject::Owner)?;
    if unlocked {
        with_lock_database(|db| db.delete_setting(RECOVERY_KEY_HASH).map_err(db_error))?;
    }
    Ok(HostValue::Bool(unlocked))
}

fn mac_login_available() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// Ask the operating system to confirm the signed-in user (Touch ID or the
/// account password on macOS, Windows Hello elsewhere). The prompt runs on
/// its own thread, so the UI thread never waits; other platforms answer
/// false.
fn mac_login(
    arguments: &gpui_shell::HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_signed_in()?;
    let locks_then = crate::account_gate::room_lock_generation();
    let reason = arguments
        .get(0)
        .and_then(HostValue::as_str)
        .filter(|reason| !reason.trim().is_empty())
        .unwrap_or("sign in as the admin")
        .to_owned();
    let (sender, receiver) = futures::channel::oneshot::channel::<bool>();
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    std::thread::Builder::new()
        .name("mac-login".into())
        .spawn(move || {
            let _ = sender.send(os_authenticate(&reason));
        })
        .map_err(db_error)?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = reason;
        let _ = sender.send(false);
    }
    Ok(async move {
        let matched = receiver.await.unwrap_or(false);
        #[cfg(test)]
        let matched = matched || MAC_LOGIN_TEST_MATCH.with(|yes| yes.get());
        #[cfg(test)]
        if matched && LOCK_AFTER_MAC_LOGIN_CHECK.with(|lock| lock.get()) {
            crate::account_gate::lock_room_unlocked();
        }
        if matched && crate::account_gate::room_lock_generation() != locks_then {
            return Ok(HostValue::Bool(false));
        }
        let client_session = matched && crate::client_session::client_session_active_here();
        if matched
            && let Some(room) = crate::owner_lock_module::first_pin_proof_required_for_open_room()
        {
            let offered = bir_core::legacy_claim::first_owner_pin_device_proof_offered(
                &bir_core::rooms::device_store_here(),
                &room,
            );
            if offered {
                crate::owner_lock_module::prove_first_pin_outside_client_session(&room)?;
            } else if client_session {
                crate::bir_module::with_account_database(|db| {
                    crate::account_gate::lock_room_unlocked();
                    crate::client_session::clear_taxpayer_sign_in(db)?;
                    Ok(())
                })?;
            }
            return Ok(HostValue::Bool(offered));
        }
        // A device login is enough to end a stale client session, but not enough to open the
        // owner's room out of it: the owner still enters the PIN or recovery key next.
        if client_session {
            crate::bir_module::with_account_database(|db| {
                crate::account_gate::lock_room_unlocked();
                crate::client_session::clear_taxpayer_sign_in(db)?;
                Ok(())
            })?;
            return Ok(HostValue::Bool(false));
        }
        let unlocked = matched
            && crate::account_gate::unlock_room(
                locks_then,
                crate::account_gate::UnlockSubject::Owner,
            )?;
        Ok(HostValue::Bool(unlocked))
    })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn os_authenticate(reason: &str) -> bool {
    // The prompt (robius-authentication) is the host's: see `Hooks`.
    crate::hooks::hooks().os_authenticate(reason)
}

/// Refuse to archive or delete the solo owner (the admin) or the reserved
/// help desk root.
fn guard_admin_taxpayer(db: &Database, root: &str, action: &str) -> Result<(), HostError> {
    if root == bir_core::tax_profile::RESERVED_ADMIN_TIN_ROOT
        || solo_admin_root(db)?.as_deref() == Some(root)
    {
        return Err(HostError::new(format!(
            "This taxpayer is the admin account and cannot be {action}."
        )));
    }
    Ok(())
}

/// Archiving or deleting one branch must not take the solo owner's last
/// usable branch with it: refuse when every other branch of the admin
/// taxpayer is already `gone`.
fn guard_last_admin_branch(
    db: &Database,
    tin: &str,
    action: &str,
    gone: impl Fn(&bir_core::profile::TaxpayerProfile) -> bool,
) -> Result<(), HostError> {
    let Some(root) = solo_admin_root(db)? else {
        return Ok(());
    };
    if tin_root_chars(tin).as_deref() != Some(root.as_str()) {
        return Ok(());
    }
    let Some(taxpayer) = db.get_taxpayer(&root).map_err(db_error)? else {
        return Ok(());
    };
    for branch in taxpayer.branches.iter().filter(|branch| branch.tin != tin) {
        if let Some(profile) = db.get_profile_by_tin(&branch.tin).map_err(db_error)?
            && !gone(&profile)
        {
            return Ok(());
        }
    }
    Err(HostError::new(format!(
        "This is the admin taxpayer's last branch and cannot be {action}."
    )))
}

fn set_taxpayer_archived(arguments: &gpui_shell::HostArguments) -> HostResult {
    let root = tin_root_argument(arguments.string(0)?)?;
    let archived = arguments.boolean(1)?;
    with_database(|db| {
        if archived {
            guard_admin_taxpayer(db, &root, "archived")?;
        }
        db.set_taxpayer_archived(&root, archived)
            .map(|_| HostValue::Null)
            .map_err(db_error)
    })
}

fn delete_taxpayer(arguments: &gpui_shell::HostArguments) -> HostResult {
    let root = tin_root_argument(arguments.string(0)?)?;
    with_database(|db| {
        guard_admin_taxpayer(db, &root, "deleted")?;
        db.delete_taxpayer(&root)
            .map(|_| HostValue::Null)
            .map_err(db_error)
    })
}

// ---------- S3: form drafts ----------

fn list_drafts(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let year = arguments.integer(1)? as u16;
    with_database(|db| {
        let rows = db
            .list_draft_summaries(&tin, year)
            .map_err(|error| HostError::new(error.to_string()))?;
        Ok(HostValue::Array(
            rows.iter()
                .map(|row| {
                    HostValue::from(
                        HostObject::new()
                            .field("id", row.id)
                            .field("tin", row.tin.as_str())
                            .field("form_code", row.form_code.as_str())
                            .field("taxable_year", row.taxable_year as i64)
                            .field(
                                "quarter",
                                row.quarter.map_or(HostValue::Null, HostValue::from),
                            )
                            .field("month", row.month.map_or(HostValue::Null, HostValue::from))
                            .field("status", format!("{:?}", row.status))
                            .field("updated_at", row.updated_at.as_str()),
                    )
                })
                .collect(),
        ))
    })
}

fn filing_status(name: &str) -> Result<bir_core::forms::FilingStatus, HostError> {
    use bir_core::forms::FilingStatus::*;
    match name {
        "Draft" => Ok(Draft),
        "Queued" => Ok(Queued),
        "Submitted" | "Filed" => Ok(Submitted),
        "Confirmed" => Ok(Confirmed),
        "Paid" => Ok(Paid),
        other => Err(HostError::new(format!("unknown filing status {other:?}"))),
    }
}

/// `quarter` argument is `Option<u8>`: pass null for annual/open-ended slots
/// and 0 for the first open-ended period (the DB auto-numbers those).
fn optional_quarter(
    arguments: &gpui_shell::HostArguments,
    index: usize,
) -> Result<Option<u8>, HostError> {
    match arguments.get(index) {
        Some(HostValue::Null) | None => Ok(None),
        Some(HostValue::Number(q)) => Ok(Some(*q as u8)),
        Some(other) => Err(HostError::new(format!(
            "quarter must be a number or null, got {}",
            other.describe()
        ))),
    }
}

fn get_form_draft(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form_code = arguments.string(1)?.to_owned();
    let year = arguments.integer(2)? as u16;
    let quarter = optional_quarter(arguments, 3)?;
    with_database(|db| {
        let draft: Option<serde_json::Value> = match form_code.as_str() {
            "2551Q" => {
                let q = quarter.unwrap_or(1);
                db.get_2551q_draft(&tin, year, q)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .map(|d| {
                        serde_json::to_value(&d).map_err(|error| HostError::new(error.to_string()))
                    })
                    .transpose()?
            }
            "1601C" => {
                let month = quarter.unwrap_or(1);
                db.get_1601c_draft(&tin, year, month)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .map(|d| {
                        serde_json::to_value(&d).map_err(|error| HostError::new(error.to_string()))
                    })
                    .transpose()?
            }
            _ => db
                .get_form_draft(&tin, &form_code, year, quarter)
                .map_err(|error| HostError::new(error.to_string()))?,
        };
        match draft {
            Some(value) => serialize(&value),
            None => Ok(HostValue::Null),
        }
    })
}

/// Fields the script reports merge over a profile-derived draft before the
/// typed save — the same overlay shape the shell UI uses, so the draft
/// keeps every engine-required field even when the UI edits a subset.
fn overlay_fields<T: serde::Serialize + serde::de::DeserializeOwned>(
    base: T,
    data: &serde_json::Value,
) -> Result<T, HostError> {
    let mut merged =
        serde_json::to_value(&base).map_err(|error| HostError::new(error.to_string()))?;
    if let (Some(target), Some(source)) = (merged.as_object_mut(), data.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    serde_json::from_value(merged).map_err(|error| HostError::new(error.to_string()))
}

/// A generic save never stores a client's `trigger_date_model`,
/// `trigger_date_entered` or `trigger_parts_typed` (D8c, P5-7). The row it
/// checks is the one the save writes
/// ([`bir_core::db::Database::form_draft_for_save`]: a new open-ended
/// entry has none); that row's three fields are kept when it is the same
/// draft (`created_at`) and holds exactly these trigger fields, otherwise
/// all three are removed — this path creates no marker itself.
fn keep_stored_trigger_flag(
    db: &Database,
    tin: &str,
    form_code: &str,
    year: u16,
    quarter: Option<u8>,
    data: &mut serde_json::Value,
) -> Result<(), HostError> {
    let Some(object) = data.as_object_mut() else {
        return Ok(());
    };
    let fields = bir_core::forms::event_trigger::trigger_paths(form_code);
    let stored: Option<serde_json::Value> = if fields.is_empty() {
        None
    } else {
        db.form_draft_for_save(tin, form_code, year, quarter)
            .map_err(|error| HostError::new(error.to_string()))?
    };
    let same = stored.filter(|stored| {
        stored.get("created_at").is_some()
            && stored.get("created_at") == object.get("created_at")
            && fields
                .iter()
                .all(|field| stored.get(*field) == object.get(*field))
    });
    // The marker is host state like the typed record beside it (decision
    // P5-7): the stored row's is copied, a missing stored marker removes
    // the client's — this save is not a creator and never mints one.
    for field in [
        "trigger_date_model",
        "trigger_date_entered",
        "trigger_parts_typed",
    ] {
        match same.as_ref().and_then(|stored| stored.get(field)) {
            Some(value) => object.insert(field.into(), value.clone()),
            None => object.remove(field),
        };
    }
    Ok(())
}

/// `submitted_dry_run`, `submitted_via_relay` and `confirmation_owner_only`
/// are the submission worker's (bir-core `background_cron`, at the moment it
/// marks a return Submitted): a save never stores a client's. Whatever this
/// save writes did not come from the worker's send (a stored return that left
/// Draft cannot be saved over).
pub(crate) fn drop_client_dry_run(data: &mut serde_json::Value) {
    let Some(object) = data.as_object_mut() else {
        return;
    };
    object.remove("submitted_dry_run");
    object.remove("submitted_via_relay");
    object.remove("confirmation_owner_only");
    object.remove("confirmation_owner_unknown");
    // The shapes that keep their lifecycle in a `lifecycle` object.
    if let Some(lifecycle) = object
        .get_mut("lifecycle")
        .and_then(serde_json::Value::as_object_mut)
    {
        lifecycle.remove("submitted_dry_run");
        lifecycle.remove("submitted_via_relay");
        lifecycle.remove("confirmation_owner_only");
        lifecycle.remove("confirmation_owner_unknown");
    }
}

fn save_form_draft(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form_code = arguments.string(1)?.to_owned();
    let year = arguments.integer(2)? as u16;
    let quarter = optional_quarter(arguments, 3)?;
    let status = filing_status(arguments.string(4)?)?;
    let mut data = to_json(arguments.value(5)?);
    drop_client_dry_run(&mut data);
    with_database(|db| {
        // The engine requires dedicated typed persistence for these two forms;
        // route them inside the host so the script keeps one uniform call.
        match form_code.as_str() {
            "2551Q" => {
                let profile = db
                    .get_profile_for_year(&tin, year)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new(format!("no profile for TIN {tin}")))?;
                let q = quarter.ok_or_else(|| {
                    HostError::new("2551Q drafts are quarterly: pass quarter 1-4")
                })?;
                let base = bir_core::forms::Form2551QDraft::new_from_profile(&profile, year, q);
                let draft = overlay_fields(base, &data)?;
                db.save_2551q_draft(&draft)
                    .map(|id| HostValue::Number(id as f64))
                    .map_err(|error| HostError::new(error.to_string()))
            }
            "1601C" => {
                let profile = db
                    .get_profile_for_year(&tin, year)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new(format!("no profile for TIN {tin}")))?;
                let month = quarter.ok_or_else(|| {
                    HostError::new("1601C drafts are monthly: pass the month in the quarter slot")
                })?;
                let base = bir_core::forms::Form1601CDraft::new_from_profile(&profile, year, month);
                let draft = overlay_fields(base, &data)?;
                db.save_1601c_draft(&draft)
                    .map(|id| HostValue::Number(id as f64))
                    .map_err(|error| HostError::new(error.to_string()))
            }
            _ => {
                keep_stored_trigger_flag(db, &tin, &form_code, year, quarter, &mut data)?;
                db.save_form_draft(&tin, &form_code, year, quarter, &status, &data)
                    .map(|id| HostValue::Number(id as f64))
                    .map_err(|error| HostError::new(error.to_string()))
            }
        }
    })
}

/// Every queued submission across profiles — the queue page's feed.
fn list_queued() -> HostResult {
    with_database(|db| {
        let summaries = db
            .list_all_queued_submissions()
            .map_err(|error| HostError::new(error.to_string()))?;
        let items: Vec<serde_json::Value> = summaries
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id,
                    "tin": s.tin,
                    "form_code": s.form_code,
                    "taxable_year": s.taxable_year,
                    "quarter": s.quarter,
                    "month": s.month,
                    "status": format!("{:?}", s.status),
                    "updated_at": s.updated_at,
                })
            })
            .collect();
        serialize(&items)
    })
}

/// Re-resolve a queueing return's confirmation email against the current
/// profile. A Buwiz address in an email box the filer did not edit on the
/// return was profile-derived and follows the row: the row's current address
/// while one belongs to this TIN, otherwise the profile's own email. A value
/// in an edited email box is never overwritten, even when it names another
/// TIN root at `buwiz.com`.
fn reresolve_queue_email(
    db: &bir_core::db::Database,
    tin: &str,
    year: u16,
    email: &mut String,
    edited_on_return: bool,
) -> Result<(), HostError> {
    if let Some(profile) = db
        .get_profile_for_year(tin, year)
        .map_err(|error| HostError::new(error.to_string()))?
    {
        *email = profile.reresolve_confirmation_email(email, edited_on_return);
    }
    Ok(())
}

/// The provenance the screen keeps on the draft: whether its email profile
/// box was edited on this return. A serialization failure is treated as
/// unedited, the same state every draft saved before `profile_edits` had.
fn email_edited_on_return<T: serde::Serialize>(form_code: &str, draft: &T) -> bool {
    serde_json::to_value(draft).is_ok_and(|draft| {
        crate::screen_form_module::email_profile_box_edited_on_return(form_code, &draft)
    })
}

/// Move a saved draft into the queue. Generic forms go through
/// `QueueableKind` + `save_queued_queueable`; the two engine-guarded forms
/// use their dedicated transition + persistence, mirroring the shell form screens.
fn queue_form_draft(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form_code = arguments.string(1)?.to_owned();
    let year = arguments.integer(2)? as u16;
    let quarter = optional_quarter(arguments, 3)?;
    if bir_core::forms::never_filed(&form_code) {
        return Err(HostError::new(
            bir_core::forms::form_2307::NEVER_FILED_REASON,
        ));
    }
    if !bir_core::forms::can_queue_for_submission(&form_code) {
        return Err(HostError::new(format!(
            "{form_code} cannot be queued for submission yet"
        )));
    }
    let queued = with_database(|db| {
        let queued: Result<i64, HostError> = (|| match form_code.as_str() {
            "2551Q" => crate::screen_form_module::out_of_line(|| {
                let q = quarter.ok_or_else(|| {
                    HostError::new("2551Q drafts are quarterly: pass quarter 1-4")
                })?;
                let mut draft = db
                    .get_2551q_draft(&tin, year, q)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No saved 2551Q draft for that period"))?;
                if let Some(profile) = db
                    .get_profile_for_year(&tin, year)
                    .map_err(|error| HostError::new(error.to_string()))?
                {
                    // The year's profile of the branch (its year facts over
                    // the flat fields). The transition still runs the page's
                    // Validate (`filing_errors`).
                    let _ = draft.reconcile_with_effective_profile(&profile);
                }
                let edited_email = email_edited_on_return("2551Q", &draft);
                reresolve_queue_email(db, &tin, year, &mut draft.email, edited_email)?;
                // A tax fact not set that changes what it files (decision 3).
                crate::screen_form_module::refuse_unset_facts_of(db, "2551Q", &draft)?;
                draft.transition_to_queued().map_err(|errors| {
                    HostError::new(
                        errors
                            .iter()
                            .map(|(field, msg)| format!("{field}: {msg}"))
                            .collect::<Vec<_>>()
                            .join("; "),
                    )
                })?;
                db.save_queued_2551q_draft_and_election(&draft)
                    .map_err(|error| HostError::new(error.to_string()))
            }),
            "1601C" => crate::screen_form_module::out_of_line(|| {
                let month = quarter
                    .ok_or_else(|| HostError::new("1601C drafts are monthly: pass the month"))?;
                let mut draft = db
                    .get_1601c_draft(&tin, year, month)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No saved 1601C draft for that period"))?;
                let edited_email = email_edited_on_return("1601C", &draft);
                reresolve_queue_email(db, &tin, year, &mut draft.email_address, edited_email)?;
                crate::screen_form_module::refuse_unset_facts_of(db, "1601C", &draft)?;
                draft.transition_to_queued().map_err(|errors| {
                    HostError::new(
                        errors
                            .iter()
                            .map(|(field, msg)| format!("{field}: {msg}"))
                            .collect::<Vec<_>>()
                            .join("; "),
                    )
                })?;
                db.save_queued_1601c_draft(&draft)
                    .map_err(|error| HostError::new(error.to_string()))
            }),
            _ => {
                use bir_core::forms::queueable::QueueableKind;
                let kind = QueueableKind::from_form_code(&form_code)
                    .ok_or_else(|| HostError::new(format!("Form {form_code} is not queueable")))?;
                bir_core::with_queueable_kind!(kind, F => crate::screen_form_module::out_of_line(|| {
                    let mut draft: F = db
                        .get_form_draft(&tin, &form_code, year, quarter)
                        .map_err(|error| HostError::new(error.to_string()))?
                        .ok_or_else(|| {
                            HostError::new(format!("No saved {form_code} draft for that period"))
                        })?;
                    {
                        let current = draft.submission_email().to_owned();
                        let mut resolved = current.clone();
                        let edited_email = email_edited_on_return(&form_code, &draft);
                        reresolve_queue_email(db, &tin, year, &mut resolved, edited_email)?;
                        if resolved != current {
                            *draft.submission_email_mut() = resolved;
                        }
                    }
                    crate::screen_form_module::refuse_unset_facts_of(db, &form_code, &draft)?;
                    draft
                        .queue(bir_core::filing_queue::QueueAuthSource::Gui)
                        .map_err(|errors| {
                            HostError::new(
                                errors
                                    .iter()
                                    .map(|(field, msg)| format!("{field}: {msg}"))
                                    .collect::<Vec<_>>()
                                    .join("; "),
                            )
                        })?;
                    db.save_queued_queueable(&draft)
                        .map_err(|error| HostError::new(error.to_string()))
                }))
            }
        })();
        queued.map(|id| HostValue::Number(id as f64))
    })?;
    wake_submission_worker();
    Ok(queued)
}

/// Cancel an unclaimed queued submission back to Draft (same guards as the
/// shell form screens: claimed or submitted work cannot be canceled this way).
fn cancel_queued(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form_code = arguments.string(1)?.to_owned();
    let year = arguments.integer(2)? as u16;
    let quarter = optional_quarter(arguments, 3)?;
    if bir_core::forms::never_filed(&form_code) {
        return Err(HostError::new(
            bir_core::forms::form_2307::NEVER_FILED_REASON,
        ));
    }
    let cancelled = with_database(|db| {
        let result: Result<(), HostError> = (|| match form_code.as_str() {
            "2551Q" => crate::screen_form_module::out_of_line(|| {
                let q = quarter.ok_or_else(|| {
                    HostError::new("2551Q drafts are quarterly: pass quarter 1-4")
                })?;
                let draft = db
                    .get_2551q_draft(&tin, year, q)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No queued 2551Q draft for that period"))?;
                db.cancel_queued_2551q_submission(&draft)
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            }),
            "1601C" => crate::screen_form_module::out_of_line(|| {
                let month = quarter
                    .ok_or_else(|| HostError::new("1601C drafts are monthly: pass the month"))?;
                let draft = db
                    .get_1601c_draft(&tin, year, month)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No queued 1601C draft for that period"))?;
                db.cancel_queued_1601c_submission(&draft)
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            }),
            _ => {
                use bir_core::forms::queueable::QueueableKind;
                let kind = QueueableKind::from_form_code(&form_code)
                    .ok_or_else(|| HostError::new(format!("Form {form_code} is not queueable")))?;
                bir_core::with_queueable_kind!(kind, F => crate::screen_form_module::out_of_line(|| {
                    let draft: F = db
                        .get_form_draft(&tin, &form_code, year, quarter)
                        .map_err(|error| HostError::new(error.to_string()))?
                        .ok_or_else(|| {
                            HostError::new(format!("No queued {form_code} draft for that period"))
                        })?;
                    db.cancel_queued_queueable(&draft)
                        .map_err(|error| HostError::new(error.to_string()))?;
                    Ok(())
                }))
            }
        })();
        result.map(|_| HostValue::Null)
    })?;
    wake_submission_worker();
    Ok(cancelled)
}

/// The sentence for an answer to a return that is not waiting for one.
const NOT_WAITING_FOR_AN_ANSWER: &str =
    "This return is not waiting for your answer about the BIR's email.";
/// The sentence while this process's worker is sending the return.
const SENDING_NOW: &str = "Buwiz Forms is sending this return now. Wait until it finishes.";
/// The sentence when the stored return moved on while the person answered.
const CHANGED_WHILE_ANSWERING: &str =
    "This return changed while you answered. Open it again to see where it is.";

/// The person's answer for a Queued return whose send ended with an unknown outcome: allowed only while the stored
/// return is Queued, claimed, and not being sent by this process's worker now.
fn refuse_unless_waiting_for_an_answer(
    db: &Database,
    id: Option<i64>,
    status: &bir_core::forms::FilingStatus,
    claimed: bool,
) -> Result<(), HostError> {
    if !matches!(status, bir_core::forms::FilingStatus::Queued) || !claimed {
        return Err(HostError::new(NOT_WAITING_FOR_AN_ANSWER));
    }
    let stored = match id {
        Some(id) => db
            .draft_summary_and_json(id)
            .map_err(|error| HostError::new(error.to_string()))?,
        None => None,
    };
    let Some((summary, json)) = stored else {
        return Err(HostError::new(CHANGED_WHILE_ANSWERING));
    };
    // The same rule the screens read: only a return they offer the two answers on takes one. A claimed return
    // whose upload never started has nothing to answer (nothing left this computer).
    match crate::send_state::send_of_stored(&summary, &json) {
        Some(state) if state.can_resolve => Ok(()),
        Some(state) if state.stage == "sending" => Err(HostError::new(SENDING_NOW)),
        _ => Err(HostError::new(NOT_WAITING_FOR_AN_ANSWER)),
    }
}

/// A core refusal of the person's answer, said plainly (the core sentence is logged).
fn answer_refused(error: bir_core::db::DbError) -> HostError {
    tracing::warn!("resolve_unknown_send: {error}");
    HostError::new(CHANGED_WHILE_ANSWERING)
}

/// What a person answered for a Queued return whose send ended with an unknown outcome (`send.stage` is
/// `needs_attention`): `"received"`, the BIR's confirmation email came, so it becomes Submitted as a real send; or
/// `"not_received"`, no email came, so it goes back to Draft (the human-confirmed abandoned-claim release) to be
/// queued again when the person is ready. The three storage shapes are picked as `cancel_queued` picks them; the
/// period is 2551Q's quarter, 1601C's month, or a generic form's stored period (`stored_period`; null is 0).
fn resolve_unknown_send(arguments: &gpui_shell::HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form_code = arguments.string(1)?.to_owned();
    let year =
        u16::try_from(arguments.integer(2)?).map_err(|_| HostError::new("year is out of range"))?;
    let period = match arguments.get(3) {
        Some(HostValue::Null) | None => None,
        Some(HostValue::Number(n)) if n.fract() == 0.0 && *n >= 0.0 => Some(*n as i64),
        Some(other) => {
            return Err(HostError::new(format!(
                "period must be a whole number or null, got {}",
                other.describe()
            )));
        }
    };
    let received = match arguments.string(4)? {
        "received" => true,
        "not_received" => false,
        other => {
            return Err(HostError::new(format!(
                "answer must be \"received\" or \"not_received\", got {other:?}"
            )));
        }
    };
    let slot = |what: &str, most: i64| -> Result<u8, HostError> {
        period
            .filter(|p| (1..=most).contains(p))
            .map(|p| p as u8)
            .ok_or_else(|| HostError::new(what.to_string()))
    };
    let reason = bir_core::db::ABANDONED_CLAIM_RELEASE_REASON;
    with_database(|db| {
        let result: Result<(), HostError> = (|| match form_code.as_str() {
            "2551Q" => crate::screen_form_module::out_of_line(|| {
                let quarter = slot("2551Q drafts are quarterly: pass quarter 1-4", 4)?;
                let draft = db
                    .get_2551q_draft(&tin, year, quarter)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No saved 2551Q return for that period"))?;
                let claimed =
                    draft.submission_claim_token.is_some() || draft.submission_claimed_at.is_some();
                refuse_unless_waiting_for_an_answer(db, draft.id, &draft.status, claimed)?;
                if received {
                    db.mark_claimed_2551q_received(&tin, year, quarter)
                        .map(|_| ())
                } else {
                    db.release_abandoned_claimed_2551q_submission(&tin, year, quarter, reason)
                        .map(|_| ())
                }
                .map_err(answer_refused)
            }),
            "1601C" => crate::screen_form_module::out_of_line(|| {
                let month = slot("1601C drafts are monthly: pass the month", 12)?;
                let draft = db
                    .get_1601c_draft(&tin, year, month)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| HostError::new("No saved 1601C return for that period"))?;
                let claimed =
                    draft.submission_claim_token.is_some() || draft.submission_claimed_at.is_some();
                refuse_unless_waiting_for_an_answer(db, draft.id, &draft.status, claimed)?;
                if received {
                    db.mark_claimed_1601c_received(&tin, year, month)
                        .map(|_| ())
                } else {
                    db.release_abandoned_claimed_1601c_submission(&tin, year, month, reason)
                        .map(|_| ())
                }
                .map_err(answer_refused)
            }),
            _ => {
                use bir_core::forms::queueable::QueueableKind;
                let kind = QueueableKind::from_form_code(&form_code)
                    .ok_or_else(|| HostError::new(format!("Form {form_code} is not queueable")))?;
                let period = period.unwrap_or(0);
                bir_core::with_queueable_kind!(kind, F => crate::screen_form_module::out_of_line(|| {
                    let draft: F = db
                        .get_queueable_draft(&tin, year, period)
                        .map_err(|error| HostError::new(error.to_string()))?
                        .ok_or_else(|| {
                            HostError::new(format!("No saved {form_code} return for that period"))
                        })?;
                    let lifecycle = draft.lifecycle();
                    refuse_unless_waiting_for_an_answer(
                        db,
                        draft.draft_id(),
                        &lifecycle.status,
                        !lifecycle.is_unclaimed(),
                    )?;
                    if received {
                        db.mark_claimed_queueable_received::<F>(&tin, year, period)
                            .map(|_| ())
                    } else {
                        db.release_abandoned_claimed_queueable::<F>(&tin, year, period, reason)
                            .map(|_| ())
                    }
                    .map_err(answer_refused)
                }))
            }
        })();
        if received && result.is_ok() {
            // The BIR's confirmation may be in the Buwiz account already.
            bir_core::background_cron::reconcile_account_confirmation_poll(db);
        }
        result.map(|()| HostValue::Null)
    })
}

/// The painted Background Tasks page merges `job_queue` rows with every
/// queued filing submission — same two sources, same label via
/// `FilingJobLabel`.
fn list_background_jobs() -> HostResult {
    with_reader(|db| {
        let mut items: Vec<serde_json::Value> = db
            .list_jobs()
            .map_err(|error| HostError::new(error.to_string()))?
            .iter()
            .map(|job| {
                serde_json::json!({
                    "kind": "job",
                    "id": job.id,
                    "name": job.name,
                    "job_type": job.job_type,
                    "cron_expr": job.cron_expr,
                    "status": job.status,
                    "retries": job.retries,
                    "last_run_at": job.last_run_at,
                    "next_run_at": job.next_run_at,
                    "created_at": job.created_at,
                    "output_log": job.output_log,
                })
            })
            .collect();
        let emails_by_tin: std::collections::HashMap<String, String> = db
            .list_profiles()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|profile| {
                profile
                    .tracking_mailbox()
                    .map(|email| (profile.tin.full(), email.to_string()))
            })
            .collect();
        for sum in db
            .list_all_queued_submissions()
            .map_err(|error| HostError::new(error.to_string()))?
        {
            let email = emails_by_tin.get(&sum.tin).map(String::as_str);
            items.push(serde_json::json!({
                "kind": "submission",
                "id": sum.id,
                "tin": sum.tin,
                "form_code": sum.form_code,
                "taxable_year": sum.taxable_year,
                "quarter": sum.quarter,
                "month": sum.month,
                "name": bir_core::job_display::FilingJobLabel::from_summary(&sum, email)
                    .submit_name(),
                "job_type": "System",
                "cron_expr": null,
                "status": format!("{:?}", sum.status),
                "retries": 0,
                "last_run_at": null,
                "next_run_at": null,
                "created_at": sum.updated_at,
                "output_log": null,
            }));
        }
        serialize(&items)
    })
}

fn delete_background_job(arguments: &gpui_shell::HostArguments) -> HostResult {
    let id = arguments.integer(0)?;
    with_database(|db| {
        db.delete_job(id)
            .map_err(|error| HostError::new(error.to_string()))?;
        Ok(HostValue::Null)
    })
}

/// Archive a job the painted way — status `Archived` via `save_job`.
fn archive_background_job(arguments: &gpui_shell::HostArguments) -> HostResult {
    let id = arguments.integer(0)?;
    with_database(|db| {
        let mut job = db
            .list_jobs()
            .map_err(|error| HostError::new(error.to_string()))?
            .into_iter()
            .find(|job| job.id == Some(id))
            .ok_or_else(|| HostError::new("No job with that id"))?;
        job.status = "Archived".to_string();
        db.save_job(job)
            .map_err(|error| HostError::new(error.to_string()))?;
        Ok(HostValue::Null)
    })
}

fn purge_archived_jobs() -> HostResult {
    with_database(|db| {
        db.delete_archived_jobs()
            .map_err(|error| HostError::new(error.to_string()))?;
        Ok(HostValue::Null)
    })
}

/// A JavaScript screen failure. `console.*` already reaches tracing as
/// `gpui_shell::script`; this is the path a caught screen error takes when
/// it never calls `console` (a failed host read, a render throw).
fn record_screen_log(arguments: &gpui_shell::HostArguments) -> HostResult {
    let level = arguments.string(0)?.to_owned();
    let message = arguments.string(1)?.to_owned();
    crate::logging::record_screen_log(&level, &message);
    Ok(HostValue::Null)
}

/// Today's rotated log (`ebirforms.YYYY-MM-DD.log`), tailed like the painted
/// Logs tab — it keeps at most the newest 5,000 lines.
pub(crate) fn job_log_tail() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let logs_path = bir_core::log_files::today_log_path(&bir_core::log_files::log_dir());
    let file_name = logs_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (content, lines) = match std::fs::read_to_string(&logs_path) {
        Ok(text) => {
            let total = text.lines().count();
            let tail = if total <= 5_000 {
                text
            } else {
                text.lines()
                    .skip(total - 5_000)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            (tail, total)
        }
        Err(_) => ("No log entries yet today.".to_string(), 0),
    };
    serialize(&serde_json::json!({
        "file_name": file_name,
        "lines": lines,
        "content": content,
    }))
}

/// The frozen print-sheet slug each form's painted `PRINT_SLUG` names.
pub fn print_slug_for(form_code: &str) -> Option<&'static str> {
    Some(match form_code {
        "0605" => "0605-1999",
        "0619E" => "0619e-2018",
        "0619F" => "0619f-2018",
        "1600PT" => "1600-pt-2018",
        "1600VT" => "1600-vt-2018",
        "1600WP" => "1600wp-2010",
        "1601C" => "1601c-2018",
        "1601EQ" => "1601eq-2019",
        "1601FQ" => "1601-fq-2020",
        "1602Q" => "1602q-2019",
        "1603Q" => "1603q-2018",
        "1604C" => "1604c-2018",
        "1604E" => "1604e-2018",
        "1604F" => "1604f-2018",
        "1606" => "1606-2018",
        "1700" => "1700-2018",
        "1701" => "1701-2018",
        "1701A" => "1701a-2018",
        "1701MS" => "1701ms-2024",
        "1701Q" => "1701q-2018",
        "1702EX" => "1702ex-2018",
        "1702MX" => "1702mx-2018c",
        "1702Q" => "1702q-2018",
        "1702RT" => "1702rt-2018c",
        "1706" => "1706-2018",
        "1707" => "1707-2021",
        "1707A" => "1707a-2021",
        "1800" => "1800-2018",
        "1801" => "1801-2018",
        "2000" => "2000-dst-2018",
        "2000OT" => "2000-ot-2018",
        "2200A" => "2200a-2020",
        "2200AN" => "2200an-2018",
        "2200C" => "2200c-2018",
        "2200M" => "2200m-2018",
        "2200P" => "2200p-2020",
        "2200S" => "2200s-2018",
        "2200T" => "2200t-2020",
        "2307" => "2307-2018",
        "2550M" => "2550m-2007",
        "2550Q" => "2550q-2024",
        "2551Q" => "2551q-2018",
        "2552" => "2552-2018",
        "2553" => "2553-1999",
        _ => return None,
    })
}

/// The receipt page a confirmed draft appends — the shell port of the painted
/// `form_html_preview_launcher::receipt_page_for`.
fn receipt_authentication_line(receipt: &bir_core::db::SubmissionReceipt) -> Option<String> {
    let verdict = receipt.authentication.clone()?;
    let authenticity = bir_core::receipt_auth::receipt_is_authenticated(&verdict);
    let reason = bir_core::receipt_auth::receipt_authentication_reason(&verdict);
    Some(match authenticity {
        bir_core::receipt_auth::Authenticity::Verified => {
            "Receipt email verified by the mailbox provider.".to_string()
        }
        bir_core::receipt_auth::Authenticity::NotVerified
        | bir_core::receipt_auth::Authenticity::NoEvidence => {
            format!("Receipt email received, not verified: {reason}.")
        }
    })
}

fn receipt_page_from_row(
    receipt: &bir_core::db::SubmissionReceipt,
    mailbox: &str,
) -> bir_sheet::ReceiptPage {
    bir_sheet::ReceiptPage {
        filename: receipt.filename.clone(),
        subject: "Tax Return Receipt Confirmation".to_string(),
        from: receipt
            .source_from
            .clone()
            .unwrap_or_else(|| "ebirforms-noreply@bir.gov.ph".to_string()),
        to: mailbox.to_string(),
        received_at: bir_core::background_cron::display_received_at(
            &receipt.received_date,
            &receipt.received_time,
        ),
        email_received_at: receipt
            .email_received_at
            .as_deref()
            .and_then(bir_core::receipt::display_email_received_at),
        authentication_line: receipt_authentication_line(receipt),
        body_text: receipt.raw_text.clone(),
        body_html: receipt
            .raw_html
            .as_deref()
            .map(bir_core::receipt::sanitized_receipt_html),
    }
}

/// The page of one stored receipt, always made from a mail the BIR sent. A receipt confirmed through the
/// Buwiz account carries no mail of its own: its page is made from the original mail kept on this device,
/// and while that mail is not here there is no page.
fn receipt_page_from_its_mail(
    db: &Database,
    mut receipt: bir_core::db::SubmissionReceipt,
    mailbox: &str,
) -> Option<bir_sheet::ReceiptPage> {
    if receipt.raw_text.trim().is_empty() && receipt.raw_html.is_none() {
        let raw = db
            .account_confirmation_raw_for_receipt(receipt.id?)
            .ok()
            .flatten()?;
        let mail = bir_core::confirmations::parse_account_confirmation_raw(&raw).ok()?;
        if mail.body_text.trim().is_empty() {
            return None;
        }
        receipt.source_from = mail.from_address;
        receipt.email_received_at = mail.date.or(receipt.email_received_at);
        receipt.raw_text = mail.body_text;
        receipt.raw_html = mail.body_html;
    }
    Some(receipt_page_from_row(&receipt, mailbox))
}

/// The receipt page of a confirmed return. The receipt under its number has to be its own: see
/// [`Database::receipt_of_confirmed_return`].
pub(crate) fn receipt_page(
    db: &Database,
    receipt_id: Option<i64>,
    submission_filename: Option<&str>,
    confirmed_at: Option<&str>,
    mailbox: &str,
) -> Option<bir_sheet::ReceiptPage> {
    let receipt = db
        .receipt_of_confirmed_return(receipt_id?, submission_filename?, confirmed_at?)
        .ok()
        .flatten()?;
    receipt_page_from_its_mail(db, receipt, mailbox)
}

#[cfg(test)]
fn receipt_belongs_to_printed_send(
    receipt: &bir_core::db::SubmissionReceipt,
    authorized_at: Option<&str>,
    submitted_at: Option<&str>,
) -> bool {
    let Some(submitted_at) = submitted_at else {
        return false;
    };
    let date_str = format!("{}T{}", receipt.received_date, receipt.received_time);
    let Ok(receipt_naive) = chrono::NaiveDateTime::parse_from_str(&date_str, "%Y-%m-%dT%H:%M:%S")
    else {
        return false;
    };
    let Some(offset) = chrono::FixedOffset::east_opt(8 * 3600) else {
        return false;
    };
    use chrono::TimeZone;
    let Some(receipt_dt) = offset.from_local_datetime(&receipt_naive).single() else {
        return false;
    };
    bir_core::filing_queue::receipt_belongs_to_this_generation(
        receipt_dt,
        authorized_at,
        submitted_at,
    )
}

/// The linked receipt page, or the still-unlinked receipt stored for this exact send.
/// An unverified receipt never becomes `receipt_id`; this fallback is what lets the
/// person open it while the return stays Submitted. The filename is not enough on an
/// amendment: the original and amendment share it, so the fallback also applies the
/// same generation check that keeps the original's mail from confirming the amendment.
#[cfg(test)]
fn receipt_page_for_send(
    db: &Database,
    receipt_id: Option<i64>,
    submission_filename: Option<&str>,
    confirmed_at: Option<&str>,
    authorized_at: Option<&str>,
    submitted_at: Option<&str>,
    mailbox: &str,
) -> Option<bir_sheet::ReceiptPage> {
    if let Some(page) = receipt_page(db, receipt_id, submission_filename, confirmed_at, mailbox) {
        return Some(page);
    }
    let filename = submission_filename?;
    db.get_submission_receipts_by_filename(filename)
        .ok()?
        .into_iter()
        .filter(|receipt| receipt_belongs_to_printed_send(receipt, authorized_at, submitted_at))
        .find_map(|receipt| receipt_page_from_its_mail(db, receipt, mailbox))
}

/// The stored draft's print field map (writer key -> value) and, for a
/// Test-only helper: resolves the period-keyed draft fields and receipt page for audit parity tests.
#[cfg(test)]
type PrintFieldsResult = Result<
    (
        std::collections::BTreeMap<String, String>,
        Option<bir_sheet::ReceiptPage>,
        bool,
        Option<i64>,
    ),
    HostError,
>;

#[cfg(test)]
pub(crate) fn print_fields(
    db: &Database,
    tin: &str,
    form_code: &str,
    year: u16,
    quarter: Option<u8>,
) -> PrintFieldsResult {
    match form_code {
        "2551Q" => crate::screen_form_module::out_of_line(|| {
            let q = quarter.ok_or_else(|| HostError::new("2551Q drafts are quarterly"))?;
            let draft = db
                .get_2551q_draft(tin, year, q)
                .map_err(|error| HostError::new(error.to_string()))?
                .ok_or_else(|| HostError::new("No saved 2551Q draft for that period"))?;
            let page = receipt_page_for_send(
                db,
                draft.receipt_id,
                draft.submission_filename.as_deref(),
                draft.confirmed_at.as_deref(),
                draft
                    .queue_authorization
                    .as_ref()
                    .map(|authorization| authorization.authorized_at.as_str()),
                draft.submitted_at.as_deref(),
                &draft.email,
            );
            Ok((
                draft.to_print_field_map(),
                page,
                is_dry_run(&draft.status, draft.submitted_dry_run),
                draft.id,
            ))
        }),
        "1601C" => crate::screen_form_module::out_of_line(|| {
            let month = quarter.ok_or_else(|| HostError::new("1601C drafts are monthly"))?;
            let draft = db
                .get_1601c_draft(tin, year, month)
                .map_err(|error| HostError::new(error.to_string()))?
                .ok_or_else(|| HostError::new("No saved 1601C draft for that period"))?;
            let page = receipt_page_for_send(
                db,
                draft.receipt_id,
                draft.submission_filename.as_deref(),
                draft.confirmed_at.as_deref(),
                draft
                    .queue_authorization
                    .as_ref()
                    .map(|authorization| authorization.authorized_at.as_str()),
                draft.submitted_at.as_deref(),
                &draft.email_address,
            );
            Ok((
                draft.to_print_field_map(),
                page,
                is_dry_run(&draft.status, draft.submitted_dry_run),
                draft.id,
            ))
        }),
        _ => {
            use bir_core::forms::queueable::QueueableKind;
            let kind = QueueableKind::from_form_code(form_code)
                .ok_or_else(|| HostError::new(format!("Form {form_code} is not printable")))?;
            bir_core::with_queueable_kind!(kind, F => crate::screen_form_module::out_of_line(|| {
                let draft: F = db
                    .get_form_draft(tin, form_code, year, quarter)
                    .map_err(|error| HostError::new(error.to_string()))?
                    .ok_or_else(|| {
                        HostError::new(format!("No saved {form_code} draft for that period"))
                    })?;
                let page = receipt_page_for_send(
                    db,
                    draft.lifecycle().receipt_id,
                    draft.lifecycle().submission_filename.as_deref(),
                    draft.lifecycle().confirmed_at.as_deref(),
                    draft
                        .lifecycle()
                        .queue_authorization
                        .as_ref()
                        .map(|authorization| authorization.authorized_at.as_str()),
                    draft.lifecycle().submitted_at.as_deref(),
                    draft.submission_email(),
                );
                Ok((draft.print_field_map(), page, is_dry_run(&draft.lifecycle().status, draft.lifecycle().submitted_dry_run), draft.draft_id()))
            }))
        }
    }
}

#[cfg(any(test, feature = "print-oracle"))]
fn html_receipt_facts(receipt: &bir_sheet::ReceiptPage) -> bir_print::frozen_html::ReceiptPage {
    bir_print::frozen_html::ReceiptPage {
        filename: receipt.filename.clone(),
        subject: receipt.subject.clone(),
        from: receipt.from.clone(),
        to: receipt.to.clone(),
        received_at: receipt.received_at.clone(),
        email_received_at: receipt.email_received_at.clone(),
        authentication_line: receipt.authentication_line.clone(),
        body_text: receipt.body_text.clone(),
        body_html: receipt.body_html.clone(),
    }
}

static NEXT_PRINT_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The next process-wide print revision. It never resets when a preview or
/// engine closes, so a reopen can never reuse an older revision.
pub(crate) fn next_print_revision() -> u64 {
    NEXT_PRINT_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The structured input of one print revision. `fields` must already be the
/// exact print-chain map (`to_print_field_map` after print zero defaults);
/// this constructor copies it unchanged.
pub(crate) fn print_state_for(
    slug: &str,
    revision: u64,
    fields: &std::collections::BTreeMap<String, String>,
    receipt: Option<&bir_sheet::ReceiptPage>,
    test_send: bool,
) -> Result<bir_sheet::PrintState, bir_sheet::PrintStateError> {
    bir_sheet::PrintState::new(slug, revision, fields.clone(), receipt.cloned(), test_send)
}

/// Transitional HTML for oracle/test paths that still compare against the old
/// writer. The structured state is the input; this is a downstream rendering
/// adapter, not the preview transport.
#[cfg(any(test, feature = "print-oracle"))]
#[doc(hidden)]
pub fn html_document_for_print_state(state: &bir_sheet::PrintState) -> Result<String, String> {
    preview_document(
        state.slug(),
        state.print_map(),
        state.receipt(),
        state.test_send(),
    )
}

/// The static print-preview document for `slug`'s filled sheet. A test send is never confirmed and never carries a
/// receipt; the sheet itself says nothing reached the BIR.
#[cfg(any(test, feature = "print-oracle"))]
pub(crate) fn preview_document_parts(
    slug: &str,
    fields: &std::collections::BTreeMap<String, String>,
    receipt: Option<&bir_sheet::ReceiptPage>,
    test_send: bool,
) -> Result<(String, String), String> {
    let html_receipt = receipt.map(html_receipt_facts);
    let html = if test_send {
        bir_print::frozen_html::filled_document_test_send(slug, fields)
    } else {
        bir_print::frozen_html::filled_document_with_receipt(slug, fields, html_receipt.as_ref())
    }?;
    let editable = crate::print_sheet::prepare_html_for(slug, &html, true);
    let static_html = crate::static_html::staticize(&editable);
    Ok((editable, static_html))
}

#[cfg(any(test, feature = "print-oracle"))]
pub(crate) fn preview_document(
    slug: &str,
    fields: &std::collections::BTreeMap<String, String>,
    receipt: Option<&bir_sheet::ReceiptPage>,
    test_send: bool,
) -> Result<String, String> {
    preview_document_parts(slug, fields, receipt, test_send).map(|(_, static_html)| static_html)
}

/// The preview window's whole title: the form number only. A taxpayer's name stays inside the sheet, never in a
/// window or print string that can reach a log — pinned by `print_preview_title_is_the_form_number_only`.
fn print_preview_title(form_code: &str) -> String {
    format!("BIR Form {form_code}")
}

/// A name no other print of this process, and no other process, uses (pid, nanos, a sequence).
/// The profile export's default file name. No TIN: it shows in save panels, Recent Items, iOS Files and Android's
/// Downloads — a random id and the date only.
fn profile_export_name() -> String {
    let date = chrono::Utc::now().format("%Y%m%d").to_string();
    format!("BIR_Profile_{}_{}.zip", preview_unique_name(), date)
}

/// The live preview window key: the saved draft row when there is one, otherwise a random
/// process-local id. Form, period and TIN-shaped values are never used as the key.
pub(crate) fn print_preview_key(form_code: &str, draft_id: Option<i64>) -> String {
    draft_id.map_or_else(
        || format!("{form_code}-preview-{}", preview_unique_name()),
        |id| format!("draft-{id}"),
    )
}

pub(crate) fn preview_unique_name() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQUENCE: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::SeqCst)
    )
}

/// Makes `dir` (and any folder above it that is missing) readable by this user only (0700 where modes exist). A folder that
/// is there already must be a real folder of this user (not a link someone left at the predictable name); it is made 0700 too.
#[cfg(test)]
pub(crate) fn preview_private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        builder.mode(0o700);
        builder.create(dir)?;
        let meta = std::fs::symlink_metadata(dir)?;
        // SAFETY: geteuid only reads the process's own id.
        if !meta.file_type().is_dir() || meta.uid() != unsafe { libc::geteuid() } {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is not a folder of this user", dir.display()),
            ));
        }
        if meta.mode() & 0o777 != 0o700 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
    #[cfg(not(unix))]
    builder.create(dir)
}

/// Writes `bytes` to a NEW file at `path` that only this user can read (0600 where modes exist): `create_new`, so a
/// name someone else made first — or a link left at it — is an error, never a file written through.
#[cfg(test)]
pub(crate) fn write_preview_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)
}

/// `{ render_key, preview_key }`. No HTML file is written: the host receives
/// the structured print input and renders it from committed sheet data.
pub(crate) fn open_print_preview(
    slug: &str,
    form_code: &str,
    _year: u16,
    preview_key: &str,
    fields: &std::collections::BTreeMap<String, String>,
    receipt: Option<&bir_sheet::ReceiptPage>,
    test_send: bool,
) -> HostResult {
    let revision = next_print_revision();
    let state = print_state_for(slug, revision, fields, receipt, test_send)
        .map_err(|error| HostError::new(error.to_string()))?;
    let render_key = state.render_key();
    let title = print_preview_title(form_code);
    crate::hooks::hooks().print_preview_request(state, title, preview_key.to_string(), form_code);
    Ok(HostObject::new()
        .field("render_key", render_key)
        .field("preview_key", preview_key)
        .into())
}

/// Close the live connection — used before a database-replace import so the
/// next `with_database` reopens the freshly extracted file (and re-acquires
/// the owner lock the closed connection was holding). The submission worker
/// shares the handle, so the connection is swapped for an in-memory
/// placeholder inside it rather than the handle being dropped: dropping it
/// would leave the worker holding the old file and its owner lock.
pub(crate) fn reset_database() -> Result<(), HostError> {
    // A folder scanned for the eBIRForms import was reviewed against the
    // database that is going away: it is not imported into the next one.
    crate::legacy_import_module::forget_scan();
    DATABASE.with(|slot| {
        let slot = slot.borrow();
        let Some(handle) = slot.as_ref() else {
            return Ok(());
        };
        // The reader holds the file open too; the reopen opens a new one.
        drop_reader();
        let placeholder = Database::open_ephemeral().map_err(db_error)?;
        *bir_core::lock_timing::lock(handle)
            .map_err(|_| HostError::new("database lock poisoned"))? = placeholder;
        RELEASED.set(true);
        Ok(())
    })
}

/// Ask the host to open a native path panel and run `work` with the path the
/// user picked.
///
/// A host call runs inside a UI update. A blocking panel would spin a nested
/// modal run loop there, so the host opens the panel after the current update
/// and answers through [`crate::hooks::PathAnswer`], on the thread that owns
/// the database slot, outside any UI borrow; `work` runs in that answer. The
/// promise answers `{ kind: "cancelled" }` when the panel is dismissed.
///
/// On Android the panel is another app's screen: the room can lock, and open
/// again, before the path arrives. The page counted its request as dismissed at
/// that lock (`nsh/lib/ownScreen.ts`), so the path is not used either.
pub(crate) fn after_path_prompt(
    prompt: impl FnOnce(crate::hooks::PathAnswer) -> bool,
    work: impl FnOnce(std::path::PathBuf) -> HostResult + 'static,
) -> Result<gpui_shell::host_modules::HostFuture, HostError> {
    let asked_at = cfg!(target_os = "android").then(crate::account_gate::room_lock_generation);
    after_path_prompt_asked_at(asked_at, prompt, work)
}

/// [`after_path_prompt`] with the room's lock generation at the request. With
/// one, a path that arrives after any later lock is answered as cancelled.
pub(crate) fn after_path_prompt_asked_at(
    asked_at: Option<u64>,
    prompt: impl FnOnce(crate::hooks::PathAnswer) -> bool,
    work: impl FnOnce(std::path::PathBuf) -> HostResult + 'static,
) -> Result<gpui_shell::host_modules::HostFuture, HostError> {
    use crate::hooks::PathChoice;
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    let answer: crate::hooks::PathAnswer = Box::new(move |choice| {
        let locked_since =
            asked_at.is_some_and(|locks| locks != crate::account_gate::room_lock_generation());
        let result = match choice {
            PathChoice::Picked(_) if locked_since => {
                Ok(HostObject::new().field("kind", "cancelled").into())
            }
            PathChoice::Picked(path) => {
                let done = work(path);
                if let Err(error) = &done {
                    tracing::warn!("Working with the file picked failed: {error}");
                }
                done
            }
            PathChoice::Cancelled => Ok(HostObject::new().field("kind", "cancelled").into()),
            PathChoice::Failed(error) => {
                tracing::warn!("The file dialog could not open: {error}");
                Err(HostError::new(format!(
                    "The file dialog could not open: {error}"
                )))
            }
        };
        let _ = sender.send(result);
    });
    if !prompt(answer) {
        tracing::warn!("The file dialog could not open: no app is running to open it");
        return Err(HostError::new("no app is running to open the file dialog"));
    }
    Ok(Box::pin(async move {
        receiver
            .await
            .unwrap_or_else(|_| Err(HostError::new("the file dialog ended without an answer")))
    }))
}

/// The page's import. The host always opens the file dialog (the script has
/// none), so the page cannot choose the file: a call that passes any
/// argument is refused before anything opens. Tests and scripted imports
/// call [`import_archive_from`] instead.
fn import_archive(
    arguments: &gpui_shell::HostArguments,
) -> Result<gpui_shell::host_modules::HostFuture, HostError> {
    if !arguments.is_empty() {
        return Err(HostError::new(
            "import_archive takes no path; the host opens the file dialog",
        ));
    }
    after_path_prompt(
        |answer| crate::hooks::hooks().prompt_for_open_path("Import", answer),
        |path| import_archive_from(&path),
    )
}

pub(crate) const RESTORE_OTHER_ACCOUNT_REFUSED: &str =
    "This backup was made by another account. It was not restored.";

fn archive_account_owner() -> Option<bir_core::export::ArchiveAccount> {
    crate::session::snapshot()
        .owner
        .map(|owner| bir_core::export::ArchiveAccount {
            origin: owner.origin,
            user_id: owner.user_id,
            practice: owner.practice,
        })
}

/// A marked backup may enter only the account that made it. An unmarked backup is an older
/// backup: the page's explicit cross-account warning is the confirmation, and this host check
/// cannot improve on it. A different mark is refused no matter what was confirmed.
fn ensure_archive_is_this_account(path: &std::path::Path) -> Result<(), HostError> {
    let marked = bir_core::export::read_archive_account(path)
        .map_err(|error| HostError::new(error.to_string()))?;
    let Some(marked) = marked else {
        return Ok(());
    };
    let Some(current) = archive_account_owner() else {
        return Err(HostError::new(RESTORE_OTHER_ACCOUNT_REFUSED));
    };
    if marked.origin == current.origin
        && marked.user_id == current.user_id
        && marked.practice == current.practice
    {
        Ok(())
    } else {
        Err(HostError::new(RESTORE_OTHER_ACCOUNT_REFUSED))
    }
}

/// Import the archive at `path`; not a verb. Archive handling stays
/// host-side and mirrors `ImportExportView`: a zip with `bir_data.db` is a
/// full database backup, one with any `profile.json` — top-level, or under
/// `Profiles/<TIN>/` in a Settings all-profiles backup — is a profile
/// export, anything else is invalid.
fn import_archive_from(path: &std::path::Path) -> HostResult {
    // What `import_profile_data` accepts: any `profile.json` — top-level
    // (one profile) or under `Profiles/<TIN>/` (the Settings all-profiles
    // backup). A database backup's marker is a top-level `bir_data.db`.
    let entry_names: Vec<String> = std::fs::File::open(path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .map(|mut archive| {
            (0..archive.len())
                .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
                .collect()
        })
        .unwrap_or_default();
    let is_db = entry_names.iter().any(|name| name == "bir_data.db");
    let is_profile = entry_names
        .iter()
        .any(|name| name.ends_with("profile.json"));

    ensure_archive_is_this_account(path)?;
    if is_db {
        with_database(|db| {
            if crate::client_session::client_scope(db)?.is_some() {
                return Err(HostError::new(
                    crate::client_session::RESTORE_DATABASE_REFUSED,
                ));
            }
            Ok(())
        })?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        return restore_database_archive(path, stamp);
    }

    if is_profile {
        return with_database(|db| {
            // #523: the way back. Before the merge writes anything, the database as it
            // is now is checkpointed and copied beside itself, exactly as the database
            // archive path does — undoing the import is putting that copy back. A
            // database with no file yet (an in-memory one) has nothing to copy.
            let db_path = db::app_database_path();
            let mut safety_copy = None;
            let mut safety_parent = None;
            let mut previous_copy_record = None;
            if !db.is_in_memory()
                && db_path.is_file()
                && let Some(parent) = db_path.parent()
            {
                db.checkpoint().map_err(|error| {
                    HostError::new(format!(
                        "Could not save a safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
                    ))
                })?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs())
                    .unwrap_or(0);
                let copy = fresh_safety_copy_path(parent, stamp);
                previous_copy_record =
                    std::fs::read_to_string(safety_copy_record_path(parent)).ok();
                if let Err(error) = copy_completed(&db_path, &copy) {
                    return Err(HostError::new(format!(
                        "Could not save a safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
                    )));
                }
                if let Err(error) = write_safety_copy_record(parent, &copy) {
                    let _ = std::fs::remove_file(&copy);
                    return Err(HostError::new(format!(
                        "Could not record the safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
                    )));
                }
                safety_parent = Some(parent.to_path_buf());
                safety_copy = Some(copy);
            }
            let imported = match crate::client_session::client_scope(db)? {
                Some(client) => bir_core::import::import_profile_data_scoped(db, path, &client),
                None => bir_core::import::import_profile_data(db, path),
            };
            if imported.is_err()
                && let Some(copy) = &safety_copy
            {
                // Only the copy this call created is removed; a pre-existing copy is never
                // mistaken for it, and a failed merge must not hide the real pre-import copy.
                let _ = std::fs::remove_file(copy);
                if let Some(parent) = &safety_parent {
                    restore_safety_copy_record(parent, previous_copy_record);
                }
            }
            if imported.is_ok()
                && let (Some(parent), Some(copy)) = (safety_parent, safety_copy)
            {
                // Prune only once the import is the reason the copy exists. A failed merge
                // leaves the pre-import copies exactly as they were.
                prune_safety_copies(&parent, Some(&copy));
            }
            match imported {
                Ok(counts) if counts.profiles_refused > 0 && counts.profiles_merged == 0 => {
                    Err(HostError::new(crate::client_session::ADD_PROFILE_REFUSED))
                }
                Ok(counts) => Ok(HostObject::new()
                    .field("kind", "profile")
                    .field("restored", counts.restored as i64)
                    .field("kept_newer", counts.kept_newer as i64)
                    .field("unmatched", counts.unmatched as i64)
                    .field("skipped_mid_send", counts.skipped_mid_send as i64)
                    .field("kept_tie", counts.kept_tie as i64)
                    .field("kept_further_along", counts.kept_further_along as i64)
                    .field("kept_device_mid_send", counts.kept_device_mid_send as i64)
                    .field("kept_file_undated", counts.kept_file_undated as i64)
                    .field("undated", counts.undated as i64)
                    .field("queued_as_draft", counts.queued_as_draft as i64)
                    .field("duplicates_merged", counts.duplicates_merged as i64)
                    .field("profiles_refused", counts.profiles_refused as i64)
                    .field("profiles_merged", counts.profiles_merged as i64)
                    .field("profile_details_kept", counts.profile_details_kept as i64)
                    .field(
                        "profile_details_filled",
                        counts.profile_details_filled as i64,
                    )
                    .field(
                        "unreadable_parts",
                        HostValue::Array(
                            counts
                                .unreadable_parts
                                .iter()
                                .map(|part| HostValue::Str(part.clone()))
                                .collect(),
                        ),
                    )
                    .into()),
                Err(error) => {
                    let text = error.to_string();
                    if text.ends_with(crate::client_session::ADD_PROFILE_REFUSED) {
                        Err(HostError::new(crate::client_session::ADD_PROFILE_REFUSED))
                    } else {
                        Err(HostError::new(text))
                    }
                }
            }
        });
    }

    Ok(HostObject::new().field("kind", "invalid").into())
}

/// Replace the open database with the one in the database archive at `archive`.
///
/// Painted flow (import_export.rs), in an order where nothing live changes
/// until the archive is known good and the restore point exists:
///
/// 1. extract the archive's database next to the live file and check it (the
///    plain SQLite header, `PRAGMA integrity_check`, the app's core tables, a
///    schema version this build opens); a bad archive stops here;
/// 2. save a safety copy of the live file under `stamp`; if that fails the
///    import stops here;
/// 3. drop the cached connection (it holds the owner lock and an open handle
///    on the file being replaced) and put the checked file in its place; if
///    that fails, the connection is reopened on the file that is still there.
pub(crate) fn restore_database_archive(archive: &std::path::Path, stamp: u64) -> HostResult {
    // The session's open room is the database slot, so it is the restore target too. A
    // single-room name or dev database must never make the import replace one file while the
    // room handle and reinstall use another.
    let session = crate::session::snapshot();
    let db_path = match session.room.map(|(_, _, _, path)| path) {
        Some(path) => path,
        // Without the open room there is no known database slot. Never fall
        // back to the default path: replacing it could destroy another database.
        None => {
            return Err(HostError::new(
                "no room is open: the database was not restored",
            ));
        }
    };
    refuse_foreign_pre_rooms_backup(archive, session.owner.as_ref())?;
    let staged = bir_core::import::stage_database_zip(archive, &db_path)
        .map_err(|error| HostError::new(error.to_string()))?;
    restore_staged_database(staged, &db_path, stamp)
}

/// #527 box 13: a `bir_data.pre-rooms-*` zip is not a device-wide backup. It belongs to the
/// account the move's durable record names; without that exact ownership proof the real restore
/// verb refuses before the archive is even staged.
fn refuse_foreign_pre_rooms_backup(
    archive: &std::path::Path,
    owner: Option<&crate::session::Owner>,
) -> Result<(), HostError> {
    let refusal = || {
        HostError::new(
            "This backup belongs to another account. Sign in as the account it belongs to before restoring it.",
        )
    };
    let unproven = || {
        HostError::new(
            "This backup cannot be restored because this device cannot prove the account it belongs to.",
        )
    };
    let layout = bir_core::rooms::Layout::here();
    if !layout.device_db().is_file() {
        return Err(unproven());
    }
    let Ok(claim) = bir_core::legacy_claim::LegacyClaim::at(layout) else {
        return Err(unproven());
    };
    let Ok(Some(record)) = claim.record() else {
        return Err(unproven());
    };
    let zip_hash = pre_rooms_archive_sha256(archive);
    let entry_hash = bir_core::legacy_claim::zip_entry_sha256(archive).ok();
    let zip_matches = zip_hash
        .as_deref()
        .is_some_and(|hash| record.zip_sha256.as_deref() == Some(hash));
    let entry_matches = entry_hash
        .as_deref()
        .is_some_and(|hash| record.raw_sha256.as_deref() == Some(hash));
    if !zip_matches && !entry_matches {
        return Ok(());
    }
    if entry_matches && !zip_matches && record.zip_sha256.is_some() {
        return Err(refusal());
    }
    let Some(owner) = owner else {
        return Err(refusal());
    };
    let owns = record.origin.as_deref() == Some(owner.origin.as_str())
        && record.user_id.as_deref() == Some(owner.user_id.as_str());
    if owns { Ok(()) } else { Err(refusal()) }
}

fn pre_rooms_archive_sha256(path: &std::path::Path) -> Option<String> {
    bir_core::legacy_claim::file_sha256(path).ok()
}

#[cfg(test)]
thread_local! {
    /// Runs once on the restoring thread between the checkpoint and the safety
    /// copy, with the database lock held: a test's writer tries to commit there.
    static AFTER_RESTORE_CHECKPOINT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once on the restoring thread after the first active-jobs check and before the room
    /// lock: a test registers a send in exactly the race window R1 closes.
    static AFTER_ACTIVE_JOBS_CHECK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
static FAIL_NEXT_RESTORE_REOPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_RESTORE_IN_PLACE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_RESTORE_INSTALL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_DATABASE_RESTORE_PLACEHOLDER_SWAP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_SAFETY_COPY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// §A.3.8: the newest 3 import safety copies per room are kept; the older ones go. The copies are
/// `bir_data.safety-<stamp>.db` of the one folder — the room's own in rooms mode — so pruning the
/// folder is pruning the room.
fn prune_safety_copies(folder: &std::path::Path, protect: Option<&std::path::Path>) {
    let mut copies: Vec<std::path::PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("bir_data.safety-"))
                })
                .collect()
        })
        .unwrap_or_default();
    // F14: by the stamp's number, not the string — string order breaks across digit lengths.
    copies.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .and_then(|name| {
                name.strip_prefix("bir_data.safety-")
                    .and_then(|rest| rest.strip_suffix(".db"))
                    .and_then(|stamp| stamp.parse::<u64>().ok())
            })
            .unwrap_or(0)
    });
    let recorded = read_safety_copy_record(folder);
    while copies.len() > 3 {
        // A backward clock can give the copy just taken the oldest stamp. That copy is the
        // one proof of what this call replaced, so pruning skips it and takes the next eldest.
        // The recorded copy is still the way back for the newest import or undo; it is never
        // pruned either, whatever its stamp.
        let Some(index) = copies.iter().position(|path| {
            Some(path.as_path()) != protect && Some(path.as_path()) != recorded.as_deref()
        }) else {
            break;
        };
        let eldest = copies.remove(index);
        // F13: a failed remove is warned, never recorded as deleted — the copy is still there.
        if let Err(error) = std::fs::remove_file(&eldest) {
            tracing::warn!(?eldest, "old import safety copy not pruned: {error}");
        }
    }
}

/// The collision-safe safety-copy name: a same-second stamp never overwrites the copy that
/// stamp already names.
fn fresh_safety_copy_path(folder: &std::path::Path, stamp: u64) -> std::path::PathBuf {
    let mut stamp = stamp;
    let mut copy = folder.join(format!("bir_data.safety-{stamp}.db"));
    while copy.exists() {
        stamp += 1;
        copy = folder.join(format!("bir_data.safety-{stamp}.db"));
    }
    copy
}

/// The room-local record of which safety copy belongs to the newest import or undo.
/// Numeric stamps alone cannot answer that after a backward clock step.
fn safety_copy_record_path(folder: &std::path::Path) -> std::path::PathBuf {
    folder.join(".bir_data.last-safety-copy")
}

fn read_safety_copy_record(folder: &std::path::Path) -> Option<std::path::PathBuf> {
    let recorded = std::fs::read_to_string(safety_copy_record_path(folder)).ok()?;
    let name = recorded.lines().next()?.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') {
        return None;
    }
    let path = folder.join(name);
    path.is_file().then_some(path)
}

fn write_safety_copy_record(
    folder: &std::path::Path,
    copy: &std::path::Path,
) -> std::io::Result<()> {
    let Some(name) = copy.file_name() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "safety copy has no file name",
        ));
    };
    let record = safety_copy_record_path(folder);
    let temp = folder.join(format!(
        ".bir_data.last-safety-copy.tmp-{}",
        std::process::id()
    ));
    let write = (|| {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(format!("{}\n", name.to_string_lossy()).as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, &record)?;
        if let Some(parent) = record.parent()
            && let Ok(folder) = std::fs::File::open(parent)
        {
            let _ = folder.sync_all();
        }
        Ok(())
    })();
    if write.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    write
}

fn restore_safety_copy_record(folder: &std::path::Path, previous: Option<String>) {
    let record = safety_copy_record_path(folder);
    match previous {
        Some(contents) => {
            let temp = folder.join(format!(
                ".bir_data.last-safety-copy.restore-{}",
                std::process::id()
            ));
            if std::fs::write(&temp, contents).is_ok() {
                let _ = std::fs::rename(&temp, &record);
            }
        }
        None => {
            let _ = std::fs::remove_file(record);
        }
    }
}

/// Rolls back the safety copy and last-import record of a database restore on every
/// early return. Only a successful install disarms it: from then on the copy is the
/// legitimate way back out of the database now in place.
struct SafetyCopyRecordGuard {
    folder: std::path::PathBuf,
    copy: std::path::PathBuf,
    previous_record: Option<String>,
    armed: bool,
}

impl SafetyCopyRecordGuard {
    fn new(
        folder: std::path::PathBuf,
        copy: std::path::PathBuf,
        previous_record: Option<String>,
    ) -> Self {
        Self {
            folder,
            copy,
            previous_record,
            armed: true,
        }
    }

    fn copy(&self) -> &std::path::Path {
        &self.copy
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for SafetyCopyRecordGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.copy);
            restore_safety_copy_record(&self.folder, self.previous_record.clone());
        }
    }
}

/// Copy `source` to `target` through a complete, fsynced temporary file beside it; only the
/// rename publishes the copy, so a crash or failure can never leave a truncated safety copy.
fn copy_completed(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "copy".to_string());
    let mut temp = target.with_file_name(format!(".{file_name}.tmp-{}", std::process::id()));
    for suffix in 0..100u32 {
        if !temp.exists() {
            break;
        }
        temp = target.with_file_name(format!(".{file_name}.tmp-{}-{suffix}", std::process::id()));
    }
    let result = (|| {
        let mut input = std::fs::File::open(source)?;
        let mut options = std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut output = options.open(&temp)?;
        std::io::copy(&mut input, &mut output)?;
        output.set_permissions(input.metadata()?.permissions())?;
        #[cfg(test)]
        if FAIL_COMPLETED_COPY_AFTER_WRITE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "the test's injected copy failure",
            ));
        }
        output.sync_all()?;
        drop(output);
        std::fs::rename(&temp, target)?;
        #[cfg(unix)]
        if let Some(folder) = target.parent()
            && let Ok(folder) = std::fs::File::open(folder)
        {
            let _ = folder.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Copy `source` logically into `target` through SQLite's online backup, fresh connections on
/// both sides. The destination is overwritten inside SQLite's own transaction, so a crash or
/// failure can leave only the destination's previous database or the complete copy — never a
/// torn mixture. Unlike copy_completed's rename this needs no handle-free target: Windows
/// refuses to rename over a file another connection holds open (os error 32), and the open
/// room holds the database across the undo.
fn backup_copy_completed(source: &std::path::Path, target: &std::path::Path) -> Result<(), String> {
    let from = rusqlite::Connection::open_with_flags(
        source,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("backup source open: {error}"))?;
    from.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| format!("backup source busy timeout: {error}"))?;
    let mut to = rusqlite::Connection::open_with_flags(
        target,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
            | rusqlite::OpenFlags::SQLITE_OPEN_CREATE
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("backup destination open: {error}"))?;
    to.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| format!("backup destination busy timeout: {error}"))?;
    let backup = rusqlite::backup::Backup::new(&from, &mut to)
        .map_err(|error| format!("backup start: {error}"))?;
    let started = std::time::Instant::now();
    loop {
        match backup
            .step(128)
            .map_err(|error| format!("backup copy: {error}"))?
        {
            rusqlite::backup::StepResult::Done => break,
            rusqlite::backup::StepResult::More => {}
            rusqlite::backup::StepResult::Busy | rusqlite::backup::StepResult::Locked => {
                if started.elapsed() > std::time::Duration::from_secs(5) {
                    return Err("the database is being written by another connection".to_string());
                }
            }
            other => return Err(format!("the database cannot be used ({other:?})")),
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

/// R1: sending pauses for the import's check-to-swap span and unpauses on every exit — success,
/// refusal or failure — re-derived from the session unless the restore cannot be proved safe
/// to unpause; a sign-out meanwhile stays paused either way.
struct UnpauseOnDrop {
    lift: bool,
}

impl UnpauseOnDrop {
    fn new() -> Self {
        bir_core::background_cron::set_submission_paused(true);
        Self { lift: true }
    }

    /// Safety beats convenience: when a restored database cannot be proved free of
    /// auto-sendable rows, the pause stays on rather than lifting into that risk.
    fn keep_paused(&mut self) {
        self.lift = false;
    }
}

impl Drop for UnpauseOnDrop {
    fn drop(&mut self) {
        if self.lift {
            crate::session::sync_pause();
        }
    }
}

/// Whether the open room has a send in flight, by the worker's room-scoped active-job keys.
fn open_room_busy(open_prefix: &str) -> bool {
    bir_core::background_cron::get_active_jobs()
        .lock()
        .map(|jobs| {
            jobs.iter()
                .any(|key| bir_core::background_cron::room_of_job_key(key) == open_prefix)
        })
        .unwrap_or(false)
}

type RestoreRoomTarget = (
    u64,
    std::sync::Arc<std::sync::Mutex<Database>>,
    std::path::PathBuf,
);

/// The session's open room as a restore-recovery target: its installed handle and the exact live
/// file that handle must be put back on after the import swap.
fn restore_room_target() -> Option<RestoreRoomTarget> {
    let snap = crate::session::snapshot();
    let (handle, _, _, path) = snap.room?;
    Some((snap.epoch, handle, path))
}

/// Make the restore's room unavailable after both reopen paths fail. A false CAS means the
/// session already moved on; log that without taxpayer or credential detail.
fn block_restore_room(epoch: u64) {
    if !crate::session::block_open_room(
        epoch,
        "the restored database could not be opened; sign in again".to_string(),
    ) {
        tracing::warn!(
            "the restore failure could not make the room unavailable: the session moved on"
        );
    }
}

/// The restore recovery reopen, with the test seam outside the shipped call.
fn reopen_restore_in_place(
    path: &std::path::Path,
    room_handle: &std::sync::Arc<std::sync::Mutex<Database>>,
) -> Result<(), String> {
    #[cfg(test)]
    if FAIL_NEXT_RESTORE_IN_PLACE.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return Err("the test's injected in-place reopen failure".to_string());
    }
    crate::open_room::reopen_in_place(path, room_handle)
}

/// #523: whether the open room's folder holds a safety copy an undo can put back —
/// the Settings row's visibility, nothing more. Answers `copies` (their count).
fn import_safety_copy_status(_arguments: &gpui_shell::HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let db_path = db::app_database_path();
    let copies = db_path
        .parent()
        .and_then(|parent| std::fs::read_dir(parent).ok())
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("bir_data.safety-")
                })
                .count()
        })
        .unwrap_or(0);
    Ok(HostObject::new().field("copies", copies as i64).into())
}

#[cfg(test)]
static FAIL_NEXT_UNDO_INSTALL_COPY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_COMPLETED_COPY_AFTER_WRITE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_RESTORE_MARK_WRITE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static FAIL_NEXT_UNDO_PLACEHOLDER_SWAP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// #523: Undo this import. The newest safety copy of the open room's folder is the
/// database as it was before the last import that touched it; undoing is putting that
/// copy back. The undo first keeps the current data as a safety copy itself, so the
/// undo can be undone. Refused while one of the account's returns is being sent, and
/// never causes a send: sending is paused for the swap exactly as at an import, and
/// every Queued row the restored copy holds is given back as a Draft with its reason
/// before that pause lifts.
fn undo_last_import(arguments: &gpui_shell::HostArguments) -> HostResult {
    crate::bir_module::with_database(|db| {
        crate::client_session::ensure_profile_creation_allowed(db)
    })?;
    if !arguments.is_empty() {
        return Err(HostError::new("undo_last_import takes no arguments"));
    }
    let db_path = db::app_database_path();
    let Some(parent) = db_path.parent().map(|path| path.to_path_buf()) else {
        return Err(HostError::new(
            "Nothing to undo: there is no copy of the data from before an import on this device.",
        ));
    };
    let mut copies: Vec<(u64, std::path::PathBuf)> = std::fs::read_dir(&parent)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter_map(|path| {
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    let stamp = name
                        .strip_prefix("bir_data.safety-")
                        .and_then(|rest| rest.strip_suffix(".db"))
                        .and_then(|stamp| stamp.parse::<u64>().ok())?;
                    Some((stamp, path))
                })
                .collect()
        })
        .unwrap_or_default();
    copies.sort_by_key(|(stamp, _)| *stamp);
    let recorded = read_safety_copy_record(&parent);
    let way_back = recorded
        .filter(|recorded| copies.iter().any(|(_, copy)| copy == recorded))
        .or_else(|| copies.pop().map(|(_, copy)| copy));
    let Some(way_back) = way_back else {
        return Err(HostError::new(
            "Nothing to undo: there is no copy of the data from before an import on this device.",
        ));
    };
    // The same pause-and-refuse rule as the import's own swap: no send may write into
    // the file while it is replaced, and the pause lifts on every safe exit.
    let mut unpause = UnpauseOnDrop::new();
    let open_prefix = crate::open_room::job_key_prefix();
    if open_room_busy(&open_prefix) {
        return Err(HostError::new(
            "A return is being sent. Try the undo again when it has finished.",
        ));
    }
    crate::account_gate::ensure_unlocked()?;
    let handle = open_database_slot()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let undo_copy: Option<std::path::PathBuf>;
    let previous_copy_record = std::fs::read_to_string(safety_copy_record_path(&parent)).ok();
    {
        let mut db = bir_core::lock_timing::lock(&handle)
            .map_err(|_| HostError::new("database lock poisoned"))?;
        if open_room_busy(&open_prefix) {
            return Err(HostError::new(
                "A return is being sent. Try the undo again when it has finished.",
            ));
        }
        db.checkpoint().map_err(|error| {
            HostError::new(format!(
                "Could not save a safety copy of the current database ({error}), so nothing was undone. The current database was left as it is."
            ))
        })?;
        // Undoing the undo: what is here now is kept first, under the undo's own stamp.
        // A same-second stamp would overwrite the copy the undo is about to install, so
        // the copy's stamp never equals an existing one.
        let copy = fresh_safety_copy_path(&parent, stamp);
        if db_path.exists()
            && let Err(error) = copy_completed(&db_path, &copy)
        {
            return Err(HostError::new(format!(
                "Could not save a safety copy of the current database ({error}), so nothing was undone. The current database was left as it is."
            )));
        }
        if let Err(error) = write_safety_copy_record(&parent, &copy) {
            let _ = std::fs::remove_file(&copy);
            return Err(HostError::new(format!(
                "Could not record the safety copy of the current database ({error}), so nothing was undone. The current database was left as it is."
            )));
        }
        #[cfg(test)]
        let mark_write =
            if FAIL_NEXT_RESTORE_MARK_WRITE.swap(false, std::sync::atomic::Ordering::SeqCst) {
                Err(std::io::Error::other(
                    "the test's injected mark-write failure",
                ))
            } else {
                bir_core::restore_guard::mark_restored_rows_pending(&db_path)
            };
        #[cfg(not(test))]
        let mark_write = bir_core::restore_guard::mark_restored_rows_pending(&db_path);
        if let Err(error) = mark_write {
            let _ = std::fs::remove_file(&copy);
            restore_safety_copy_record(&parent, previous_copy_record.clone());
            return Err(HostError::new(format!(
                "Could not mark the restored database as unchecked ({error}), so nothing was undone. The current database was left as it is."
            )));
        }
        undo_copy = Some(copy);
        crate::legacy_import_module::forget_scan();
        drop_reader();
        #[cfg(test)]
        let placeholder_swap =
            if FAIL_NEXT_UNDO_PLACEHOLDER_SWAP.swap(false, std::sync::atomic::Ordering::SeqCst) {
                Err(bir_core::db::DbError::Other(
                    "the test's injected undo placeholder failure".to_string(),
                ))
            } else {
                Database::open_ephemeral()
            };
        #[cfg(not(test))]
        let placeholder_swap = Database::open_ephemeral();
        *db = match placeholder_swap {
            Ok(database) => database,
            Err(error) => {
                let _ = bir_core::restore_guard::clear_restored_rows_pending(&db_path);
                return Err(db_error(error));
            }
        };
        RELEASED.set(true);
    }
    let undo_copy = undo_copy.expect("the copy was recorded before the lock closed");
    let remove_failed_copy = || {
        // A failed undo is not a new way-back point. Remove only the copy this call made
        // and put the prior newest-copy record back, so a retry cannot restore identical data.
        let _ = std::fs::remove_file(&undo_copy);
        restore_safety_copy_record(&parent, previous_copy_record.clone());
    };

    // The copy goes back logically through SQLite's online backup, never by replacing the
    // file: Windows refuses to rename over a file another connection holds open (os error 32),
    // and the open room holds the database across the undo. The backup writes inside SQLite's
    // own transaction, so a failure leaves the live database whole — and the way-back copy is
    // still on disk beside it either way.
    #[cfg(test)]
    let fail_install_copy =
        FAIL_NEXT_UNDO_INSTALL_COPY.swap(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(test))]
    let fail_install_copy = false;
    let install: Result<(), String> = if fail_install_copy {
        Err("the test's injected copy failure".to_string())
    } else {
        backup_copy_completed(&way_back, &db_path)
    };

    #[cfg(test)]
    let fail_undo_reopen =
        FAIL_NEXT_RESTORE_REOPEN.swap(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(test))]
    let fail_undo_reopen = false;
    let recovery = match restore_room_target() {
        Some((epoch, room_handle, path)) => {
            if install.is_ok() {
                let fresh = if fail_undo_reopen {
                    Err("the test's injected reopen failure".to_string())
                } else {
                    crate::open_room::reopen_fresh(&path)
                };
                match fresh {
                    Ok(handle) => {
                        if !crate::session::reinstall_room(epoch, handle, path.clone()) {
                            tracing::warn!(
                                "the room did not reinstall on the undone file: the session moved on"
                            );
                        }
                        Ok(())
                    }
                    Err(error) => {
                        if fail_undo_reopen {
                            Err(format!(
                                "{error}; the test's injected in-place reopen failure"
                            ))
                        } else {
                            crate::open_room::reopen_in_place(&path, &room_handle)
                                .map_err(|recovery| format!("{error}; {recovery}"))
                        }
                    }
                }
            } else if fail_undo_reopen {
                Err("the test's injected in-place reopen failure".to_string())
            } else {
                crate::open_room::reopen_in_place(&path, &room_handle)
            }
        }
        None => open_database_slot()
            .map(|_| ())
            .map_err(|slot_error| slot_error.to_string()),
    };

    if let Err(error) = install {
        let _ = bir_core::restore_guard::clear_restored_rows_pending(&db_path);
        remove_failed_copy();
        return if let Err(recovery) = recovery {
            Err(HostError::new(format!(
                "Could not put the copy back ({error}); the database was left as it is, but the open room could not be reopened ({recovery})."
            )))
        } else {
            Err(HostError::new(format!(
                "Could not put the copy back ({error}); the database was left as it is."
            )))
        };
    }

    // Demote the bytes that will actually be open, before any room reinstall or pause
    // decision. This never depends on whichever database a session slot happens to hold.
    let demoted = (|| -> Result<u32, HostError> {
        let restored = Database::open(&db_path).map_err(db_error)?;
        bir_core::import::demote_restored_queued_returns(&restored).map_err(db_error)
    })();
    let demotion_error = match demoted {
        Ok(_) => bir_core::restore_guard::clear_restored_rows_pending(&db_path)
            .err()
            .map(|error| error.to_string()),
        Err(error) => Some(error.to_string()),
    };
    if let Some(error) = demotion_error {
        remove_failed_copy();
        unpause.keep_paused();
        let recovery_note = recovery
            .as_ref()
            .err()
            .map(|recovery| format!(" The open room could not be reopened ({recovery})."))
            .unwrap_or_default();
        return Err(HostError::new(format!(
            "The database was put back, but its restored queued returns could not be made safe ({error}). Sending for this room stays blocked until they can be checked; contact support before queueing or sending them again.{recovery_note}"
        )));
    }

    if let Err(recovery) = recovery {
        remove_failed_copy();
        return Err(HostError::new(format!(
            "The database was put back, but the open room could not be reopened ({recovery})."
        )));
    }

    prune_safety_copies(&parent, Some(&undo_copy));
    Ok(HostObject::new().field("kind", "undone").into())
}

/// Steps 2 and 3 of [`restore_database_archive`] for a database already
/// staged and checked. The staged file is removed on every path out.
fn restore_staged_database(
    staged: bir_core::import::StagedDatabase,
    db_path: &std::path::Path,
    stamp: u64,
) -> HostResult {
    // #527 box 24: the room identity is captured before the long staging/copy work. A close
    // (or a close and another open) moves the epoch or generation, and the checked file is
    // never installed into the session that comes next.
    let start_snap = crate::session::snapshot();
    let start_room = start_snap
        .room
        .as_ref()
        .and_then(|(_, generation, _, path)| {
            (path == db_path).then_some((start_snap.epoch, *generation))
        });
    // F1' + R1: pause first, so no send can start in the gap between the check and the swap; then
    // refuse while a send is in flight — it holds the old Arc, and were the install to swap the file
    // under it, its receipt and status would land in the placeholder and be lost. The pause lifts
    // on every exit, the refusal's included: a failed import never leaves sending paused.
    let _unpause = UnpauseOnDrop::new();
    // Narrowed to the open room's jobs once keys carry the room (F6): another account's send in
    // flight writes into its own room's file, never into the one this import replaces.
    let open_prefix = crate::open_room::job_key_prefix();
    if open_room_busy(&open_prefix) {
        return Err(HostError::new(
            "A return is being sent. Try the import again when it has finished.",
        ));
    }
    #[cfg(test)]
    AFTER_ACTIVE_JOBS_CHECK.with(|hook| hook.borrow_mut().take().map(|hook| hook()));
    let mut restore_copy_guard: Option<SafetyCopyRecordGuard> = None;
    if db_path.exists()
        && let Some(parent) = db_path.parent()
    {
        crate::account_gate::ensure_unlocked()?;
        let handle = open_database_slot()?;
        // One lock across the checkpoint, the safety copy and the swap. The
        // submission worker writes through this same connection (the one
        // `Arc<Mutex<Database>>`), and no other connection of this process
        // writes (the reader is read-only, another process is kept out by the
        // owner lock), so while it is held nothing commits and no
        // auto-checkpoint writes the main file: the copy holds every commit,
        // and the connection let go is the one it was copied from.
        let mut db = bir_core::lock_timing::lock(&handle)
            .map_err(|_| HostError::new("database lock poisoned"))?;
        // R1: re-check under the room lock. A send that registered after the first check cannot
        // pass this one and then write into the file being swapped out.
        if open_room_busy(&open_prefix) {
            return Err(HostError::new(
                "A return is being sent. Try the import again when it has finished.",
            ));
        }
        // Flush the WAL first: a raw copy of bir_data.db alone can miss
        // commits still living in -wal, and this copy is the restore
        // point if the replace goes wrong. A checkpoint a reader keeps from
        // finishing is an error: the import stops here, before the copy and
        // before the install deletes any -wal or -shm, with the live database
        // as it was.
        db.checkpoint().map_err(|error| match error {
            // The one a person can act on, in words without the log's detail.
            bir_core::db::DbError::InUseElsewhere(detail) => {
                tracing::warn!("database import stopped: checkpoint held back ({detail})");
                HostError::new(
                    "The database is in use elsewhere (another program has it open, or this app is still reading it), so nothing was imported. Wait a moment, close any other program that uses it, and try again. The current database was left as it is.",
                )
            }
            error => HostError::new(format!(
                "Could not save a safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
            )),
        })?;
        #[cfg(test)]
        AFTER_RESTORE_CHECKPOINT.with(|hook| hook.borrow_mut().take().map(|hook| hook()));
        let copy = fresh_safety_copy_path(parent, stamp);
        #[cfg(test)]
        if FAIL_NEXT_SAFETY_COPY.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(HostError::new(
                "Could not save a safety copy of the current database (the test's injected copy failure), so nothing was imported. The current database was left as it is.",
            ));
        }
        if let Err(error) = copy_completed(db_path, &copy) {
            return Err(HostError::new(format!(
                "Could not save a safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
            )));
        }
        let previous_copy_record = std::fs::read_to_string(safety_copy_record_path(parent)).ok();
        if let Err(error) = write_safety_copy_record(parent, &copy) {
            let _ = std::fs::remove_file(&copy);
            return Err(HostError::new(format!(
                "Could not record the safety copy of the current database ({error}), so nothing was imported. The current database was left as it is."
            )));
        }
        restore_copy_guard = Some(SafetyCopyRecordGuard::new(
            parent.to_path_buf(),
            copy,
            previous_copy_record,
        ));
        // What `reset_database` does, under the lock already held: the
        // database a folder was scanned against for the eBIRForms import
        // goes away here, so that scan is let go and never imported into the
        // restored one.
        crate::legacy_import_module::forget_scan();
        drop_reader();
        #[cfg(test)]
        if FAIL_NEXT_DATABASE_RESTORE_PLACEHOLDER_SWAP
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HostError::new(
                "the test's injected database-restore placeholder failure",
            ));
        }
        if let Some((start_epoch, start_generation)) = start_room {
            let now = crate::session::snapshot();
            let same_room = now.epoch == start_epoch
                && now.room.as_ref().is_some_and(|(_, generation, _, path)| {
                    *generation == start_generation && path == db_path
                });
            if !same_room {
                return Err(HostError::new(
                    "The room closed during the import, so nothing was imported. The current database was left as it is.",
                ));
            }
        }
        *db = Database::open_ephemeral().map_err(db_error)?;
        RELEASED.set(true);
    } else {
        reset_database()?;
    }
    #[cfg(test)]
    let injected_install_failure =
        FAIL_NEXT_RESTORE_INSTALL.swap(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(test))]
    let injected_install_failure = false;
    let install = if injected_install_failure {
        Err(bir_core::db::DbError::Io(std::io::Error::other(
            "the test's injected install failure",
        )))
    } else if let Some((start_epoch, start_generation)) = start_room {
        match crate::session::with_same_room_open(
            start_epoch,
            start_generation,
            db_path,
            move || staged.install(),
        ) {
            Some(result) => result,
            None => {
                return Err(HostError::new(
                    "The room closed during the import, so nothing was imported. The current database was left as it is.",
                ));
            }
        }
    } else {
        staged.install()
    };
    match install {
        Ok(()) => {
            if let Some(mut guard) = restore_copy_guard.take() {
                prune_safety_copies(&guard.folder, Some(guard.copy()));
                guard.disarm();
            }
            // F1: in rooms mode nothing may serve the ephemeral placeholder past the install —
            // the room reopens on the restored file at once, a new Arc and a new generation,
            // reinstalled into the machine. §5.8's wider boundary — the importing flag, the
            // epoch CAS and the room-lock re-check — remains the send worker's concern.
            if let Some((epoch, room_handle, path)) = restore_room_target() {
                #[cfg(test)]
                let reopen =
                    if FAIL_NEXT_RESTORE_REOPEN.swap(false, std::sync::atomic::Ordering::SeqCst) {
                        Err("the test's injected reopen failure".to_string())
                    } else {
                        crate::open_room::reopen_fresh(&path)
                    };
                #[cfg(not(test))]
                let reopen = crate::open_room::reopen_fresh(&path);
                match reopen {
                    Ok(handle) => {
                        if !crate::session::reinstall_room(epoch, handle, path.clone()) {
                            tracing::warn!(
                                "the room did not reinstall on the restored file: the session moved on"
                            );
                        }
                    }
                    Err(error) => {
                        tracing::warn!("the room did not reopen on the restored file: {error}");
                        let recovery = reopen_restore_in_place(&path, &room_handle);
                        if let Err(recovery) = recovery {
                            block_restore_room(epoch);
                            return Err(HostError::new(format!(
                                "The database was restored, but the open room could not be reopened ({error}); recovery also failed ({recovery})."
                            )));
                        }
                    }
                }
            }
            Ok(HostObject::new().field("kind", "database").into())
        }
        Err(error) => {
            drop(restore_copy_guard.take());
            // Back on the file that is still there, now rather than at the next call. In rooms
            // mode the session's handle itself is reopened: open_database_slot would only answer
            // the same Arc, still holding the ephemeral placeholder.
            let target = restore_room_target();
            let recovery = match &target {
                Some((_, room_handle, path)) => reopen_restore_in_place(path, room_handle),
                None => open_database_slot()
                    .map(|_| ())
                    .map_err(|slot_error| slot_error.to_string()),
            };
            let message = match recovery {
                Ok(()) => error.to_string(),
                Err(recovery) => {
                    if let Some((epoch, _, _)) = target {
                        block_restore_room(epoch);
                    }
                    format!(
                        "{error}; the open room could not be put back on its database ({recovery})"
                    )
                }
            };
            Err(HostError::new(message))
        }
    }
}

/// The page's export: `tin`'s profile as a `.zip` archive under the host's
/// save dialog. The page never chooses the file — the same rule as
/// `import_archive` — so anything after `(tin, pin)`, or a `pin` that is
/// not a string or `null`, is refused before anything opens. Tests and
/// scripted exports call [`export_profile_to`] instead.
///
/// A taxpayer with a PIN exports only under it: the PIN is checked under
/// the same rate limiter as [`verify_taxpayer_pin`], and a refusal —
/// "This profile's PIN is required to export it." or "Wrong PIN." —
/// happens before the dialog, so no archive exists without authorization.
/// A taxpayer without a PIN exports ungated; an authenticator alone is not
/// a PIN.
fn export_profile(
    arguments: &gpui_shell::HostArguments,
) -> Result<gpui_shell::host_modules::HostFuture, HostError> {
    if arguments.len() > 2 {
        return Err(HostError::new(
            "export_profile takes no path; the host opens the save dialog",
        ));
    }
    let tin = arguments.string(0)?.to_string();
    if !client_scope_allows_tin(&tin)? {
        return Err(HostError::new(
            "A taxpayer session cannot export another taxpayer.",
        ));
    }
    let pin = match arguments.get(1) {
        None | Some(HostValue::Null) => None,
        Some(HostValue::Str(pin)) => Some(pin.clone()),
        Some(_) => {
            return Err(HostError::new(
                "export_profile takes no path; the host opens the save dialog",
            ));
        }
    };
    // The profile names its taxpayer's root, the way `set_profile_pin`
    // resolves a branch TIN; an unknown TIN is refused before the dialog.
    let tin_root = with_database(|db| {
        tin_root_chars(&get_profile_by_tin(db, &tin)?.tin.full().to_string())
            .ok_or_else(|| HostError::new("The profile's TIN is not valid."))
    })?;
    let mut rehash = None;
    let authorized = auth_limiter::guarded_client(&tin_root, || {
        with_database(|db| {
            // The taxpayer's PIN, else a branch copy: the PIN the export itself
            // checks (`bir_core::export::client_pin_hash`).
            match bir_core::export::client_pin_hash(db, &tin).map_err(db_error)? {
                // Nothing to check — an authenticator alone is not a PIN —
                // and nothing counts against the limiter.
                None => Ok(true),
                Some(_) if pin.is_none() => Err(HostError::new(
                    "This profile's PIN is required to export it.",
                )),
                Some(hash) => Ok(pin.as_deref().is_some_and(|pin| {
                    let (matched, upgrade) = client_pin_check(&tin_root, Some(hash.as_str()), pin);
                    rehash = upgrade;
                    matched
                })),
            }
        })
    })?;
    start_rehash_after(authorized, rehash);
    if !authorized {
        return Err(HostError::new("Wrong PIN."));
    }

    let file_name = profile_export_name();
    if let Some(download) = crate::hooks::hooks().export_profile_download(&file_name, &mut |path| {
        export_profile_to(&tin, pin.as_deref(), path)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }) {
        return Ok(Box::pin(downloaded_export(download)));
    }
    let directory = std::env::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/"));
    after_path_prompt(
        move |answer| crate::hooks::hooks().prompt_for_save_path(&directory, &file_name, answer),
        move |path: std::path::PathBuf| export_profile_to(&tin, pin.as_deref(), &path),
    )
}

async fn downloaded_export(download: crate::hooks::DownloadExport) -> HostResult {
    Ok(match download.await.map_err(HostError::new)? {
        Some(path) => HostObject::new()
            .field("kind", "exported")
            .field("path", path)
            .into(),
        None => HostObject::new().field("kind", "cancelled").into(),
    })
}

/// Write `tin`'s profile archive to `path`; not a verb. The PIN gate is
/// bir-core's: [`export_profile_data`](bir_core::export_profile_data)
/// refuses a PIN'd taxpayer without its PIN before the file exists, so a
/// refusal here leaves nothing on disk either.
fn export_profile_to(tin: &str, pin: Option<&str>, path: &std::path::Path) -> HostResult {
    with_database(|db| {
        bir_core::export_profile_data(db, tin, path, pin).map_err(db_error)?;
        if let Some(account) = archive_account_owner() {
            bir_core::export::write_archive_account(path, &account).map_err(db_error)?;
        }
        Ok(HostObject::new()
            .field("kind", "exported")
            .field("path", path.display().to_string())
            .into())
    })
}

/// Tax deadlines feed for the calendar page.
fn list_deadlines() -> HostResult {
    with_database(|db| {
        db.list_tax_deadlines()
            .map_err(|error| HostError::new(error.to_string()))
            .and_then(|deadlines| serialize(&deadlines))
    })
}

/// Pick up route-3 filings the account server is holding for this computer.
///
/// Each row is gated by the standing send OK and by the host's agent send
/// ([`crate::hooks::Hooks::agent_send_draft`]),
/// which runs the page's Validate before queueing. The server never contacts BIR.
#[cfg(not(feature = "agent"))]
fn pull_device_filings() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    Ok(HostValue::Null)
}

#[cfg(feature = "agent")]
fn pull_device_filings() -> HostResult {
    pull_device_filings_agent()
}

#[cfg(feature = "agent")]
fn pull_device_filings_agent() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let Some((origin, token)) = crate::cloud_account::device_poll_auth() else {
        return Ok(HostValue::Null);
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|error| HostError::new(error.to_string()))?;
    let url = format!("{}/api/device-filings", origin.trim_end_matches('/'));
    let response = match client
        .get(&url)
        .header("authorization", format!("Bearer {token}"))
        .send()
    {
        Ok(response) if response.status().is_success() => response,
        _ => return Ok(HostValue::Null),
    };
    let text = response.text().unwrap_or_default();
    let body: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    let Some(filings) = body.get("filings").and_then(|value| value.as_array()) else {
        return Ok(HostValue::Null);
    };
    let mut message: Option<String> = None;
    for filing in filings {
        let id = filing
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let outcome = with_database(|db| accept_device_filing(db, filing).map_err(HostError::new))?;
        let status = outcome
            .get("status")
            .and_then(|value| value.as_str())
            .unwrap_or("failed");
        // A missing grant leaves the server row queued. Invalid and picked
        // are reported so the assistant can read them.
        if status != "approval_required" {
            let report = if status == "queued" { "picked" } else { status };
            let payload = serde_json::json!({
                "status": report,
                "error_summary": outcome.get("message").and_then(|value| value.as_str()).unwrap_or(""),
                "field_errors": outcome.get("field_errors").cloned().unwrap_or(serde_json::json!([])),
            });
            let _ = client
                .post(format!("{url}/{id}"))
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(payload.to_string())
                .send();
        }
        if status == "queued" {
            wake_submission_worker();
            message = Some(
                outcome
                    .get("message")
                    .and_then(|value| value.as_str())
                    .unwrap_or("Picked up a queued filing.")
                    .to_string(),
            );
        } else if status == "approval_required" {
            message = Some(
                "A filing is waiting. Grant a standing OK on the taxpayer page before it can upload."
                    .to_string(),
            );
        } else if status == "invalid" {
            message = Some(
                outcome
                    .get("message")
                    .and_then(|value| value.as_str())
                    .unwrap_or("A queued filing failed validation.")
                    .to_string(),
            );
        }
    }
    match message {
        Some(message) => serialize(&serde_json::json!({"message": message, "icon": "send"})),
        None => Ok(HostValue::Null),
    }
}

/// Writes the boxes a standing send gives, an item's line and its added rows
/// as one list, and returns those the return does not take, each with why.
#[cfg(feature = "agent")]
pub(crate) fn fill_standing(
    kind: bir_core::forms::agent::AgentFormKind,
    draft: &mut serde_json::Value,
    fields: &serde_json::Map<String, serde_json::Value>,
) -> Vec<serde_json::Value> {
    use crate::screen_form_module::added_rows;
    let before = draft.clone();
    let joined = added_rows::joined(kind, draft, fields);
    let mut refused = joined.refused.clone();
    added_rows::before_writes(kind, draft, joined.fields.keys());
    // The message means its final answers, not the order its boxes come in:
    // the same order as the assistant's own fill (`Session::form_fill`).
    let mut ordered: Vec<_> = joined.fields.iter().collect();
    ordered.sort_by_key(|(key, value)| !bir_core::forms::agent::not_chosen(kind, key, value));
    if kind.form_code() == "1701MS" {
        ordered.sort_by_key(|(key, value)| bir_core::forms::agent::ms_part_reset_order(key, value));
    }
    ordered.sort_by_key(|(key, _)| bir_core::forms::agent::batch_order(kind, key));
    for (key, value) in ordered {
        if let Err(why) = bir_core::forms::agent::fill(kind, draft, key, value, None) {
            refused.insert(key.clone(), why.into());
        }
    }
    added_rows::after_writes(kind, &before, draft);
    joined
        .named_reasons(fields, refused)
        .into_iter()
        .map(|(key, why)| serde_json::json!({"field": key, "message": why}))
        .collect()
}

#[cfg(feature = "agent")]
pub(crate) fn accept_device_filing(
    db: &bir_core::db::Database,
    filing: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    use bir_core::forms::agent::AgentFormKind;
    let code = filing
        .get("form_code")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let kind = AgentFormKind::from_code(code).ok_or_else(|| format!("unknown form `{code}`"))?;
    let tin = filing
        .get("tin")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let year = filing
        .get("tax_year")
        .and_then(|value| value.as_u64())
        .unwrap_or(0) as u16;
    if let Some(client) =
        crate::client_session::client_scope(db).map_err(|error| error.to_string())?
    {
        let filing_root: String = tin
            .chars()
            .filter(|ch| !matches!(ch, '-' | ' '))
            .take(9)
            .collect();
        if filing_root != client {
            return Ok(serde_json::json!({
                "ok": false,
                "status": "invalid",
                "pending": false,
                "queued": false,
                "filed": false,
                "form": kind.form_code(),
                "message": "A client session cannot queue another taxpayer's filing.",
            }));
        }
    }
    if !db
        .has_send_grant(&tin, kind.form_code())
        .map_err(|error| error.to_string())?
    {
        return Ok(serde_json::json!({
            "ok": false,
            "status": "approval_required",
            "pending": true,
            "queued": false,
            "filed": false,
            "form": kind.form_code(),
            "message": "A filing is waiting for a standing OK.",
        }));
    }
    // The return the form's page would open: a filing that names no month or
    // quarter for a form that needs one says so, and nothing is queued.
    let given = filing
        .get("period")
        .and_then(|value| value.as_i64())
        .unwrap_or(0);
    let period = match crate::screen_form_module::page_period(kind.form_code(), given) {
        Ok(period) => period,
        Err(why) => {
            return Ok(serde_json::json!({
                "ok": false,
                "status": "invalid",
                "pending": false,
                "queued": false,
                "filed": false,
                "form": kind.form_code(),
                "message": why,
            }));
        }
    };
    let profile = db
        .get_profile_for_year(&tin, year)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("no taxpayer profile for {tin}"))?;
    let mut draft =
        crate::screen_form_module::load_draft(db, kind, &profile, year, period, false, None)?;
    if let Some(fields) = filing.get("fields").and_then(|value| value.as_object()) {
        let fill_errors = fill_standing(kind, &mut draft, fields);
        if !fill_errors.is_empty() {
            return Ok(serde_json::json!({
                "ok": false,
                "status": "invalid",
                "queued": false,
                "filed": false,
                "form": kind.form_code(),
                "field_errors": fill_errors,
                "message": "A box could not be filled. Nothing was queued.",
            }));
        }
    }
    crate::hooks::hooks().agent_send_draft(db, kind, &mut draft)
}

/// The script is on the main window (`open`) or back on the gate, first
/// launch, or the sign-in screen. Rebuilds the menu bar to match.
fn shell_set_chrome(arguments: &gpui_shell::HostArguments) -> HostResult {
    let open = arguments.boolean(0)?;
    crate::hooks::hooks().set_shell_chrome_open(open);
    crate::hooks::hooks().refresh_menu();
    Ok(HostValue::Null)
}

/// Next command the agent host queued for the script, or null.
///
/// The TCP thread never touches the window. It posts work; the GPUI timer
/// runs the host op and pushes a command here; the script polls this.
fn agent_take() -> HostResult {
    // Queued UI commands are tools. A locked gate must not apply them.
    crate::account_gate::ensure_unlocked()?;
    let command = crate::hooks::hooks().agent_pop_command();
    match command {
        Some(value) => Ok(HostValue::Str(value.to_string())),
        None => Ok(HostValue::Null),
    }
}

/// The module the app's JavaScript imports as `"bir"`.
pub fn module() -> HostModule {
    // F11: the door's dispatch choke point drains the machine's menu-and-chrome notice onto
    // whatever engine thread the dispatch arrived on (the shim runs it at every call).
    gpui_shell::host_modules::set_dispatch_hook(Box::new(crate::session::drain_menu_notice));
    let module = HostModule::new("bir")
        .function("system_info", |_| system_info())
        .function("set_global_hotkey", set_global_hotkey)
        .function("set_log_retention", set_log_retention)
        .function("update_status", |_| update_status())
        .function("install_update", |_| install_update())
        .function("dismiss_update", |_| dismiss_update())
        .function("check_for_updates", |_| check_for_updates())
        .function("set_auto_update_download", set_auto_update_download)
        .function("list_profiles", |_| list_profiles())
        .function("forms_catalog", |_| forms_catalog())
        .function("get_setting", get_setting)
        .function("set_setting", set_setting)
        .function("profile_detail", profile_detail)
        .function("save_profile", save_profile)
        .function("set_profile_archived", set_profile_archived)
        .function("delete_profile", delete_profile)
        .function("set_profile_pin", set_profile_pin)
        .function("set_profile_totp", set_profile_totp)
        .function("auth_state", |_| auth_state())
        .function("taxpayer_auth", taxpayer_auth)
        .function("set_taxpayer_pin", set_taxpayer_pin)
        .async_function("set_client_pin", set_client_pin)
        .function("set_taxpayer_totp", set_taxpayer_totp)
        .function("verify_taxpayer_pin", verify_taxpayer_pin)
        .function("verify_taxpayer_totp", verify_taxpayer_totp)
        .function("sign_in_taxpayer_pin", sign_in_taxpayer_pin)
        .function("sign_in_taxpayer_totp", sign_in_taxpayer_totp)
        .function("open_taxpayer_with_admin_pin", open_taxpayer_with_admin_pin)
        .function(
            "open_taxpayer_with_admin_totp",
            open_taxpayer_with_admin_totp,
        )
        .function("verify_admin_pin", verify_admin_pin)
        .function("verify_admin_totp", verify_admin_totp)
        .function("set_admin_pin", set_admin_pin)
        .function("set_admin_totp", set_admin_totp)
        .function("setup_solo", setup_solo)
        .function("setup_helpdesk", setup_helpdesk)
        .function("change_owner", change_owner)
        .function("change_to_helpdesk", change_to_helpdesk)
        .function("create_recovery_key", |_| create_recovery_key())
        .function("use_recovery_key", use_recovery_key)
        .async_function("mac_login", mac_login)
        .function("set_taxpayer_archived", set_taxpayer_archived)
        .function("delete_taxpayer", delete_taxpayer)
        .function("generate_totp_secret", generate_totp_secret)
        .function("delete_setting", delete_setting)
        .function("list_drafts", list_drafts)
        .function("get_form_draft", get_form_draft)
        .function("save_form_draft", save_form_draft)
        .function("list_queued", |_| list_queued())
        .function("queue_form_draft", queue_form_draft)
        .function("cancel_queued", cancel_queued)
        .function("resolve_unknown_send", resolve_unknown_send)
        .function("list_deadlines", |_| list_deadlines())
        .async_function("import_archive", import_archive)
        .function("undo_last_import", undo_last_import)
        .function("import_safety_copy_status", import_safety_copy_status)
        .async_function("export_profile", export_profile)
        .function("list_background_jobs", |_| list_background_jobs())
        .function("delete_background_job", delete_background_job)
        .function("archive_background_job", archive_background_job)
        .function("purge_archived_jobs", |_| purge_archived_jobs())
        .function("job_log_tail", |_| job_log_tail())
        .function("record_screen_log", record_screen_log)
        .function("agent_take", |_| agent_take())
        .function("pull_device_filings", |_| pull_device_filings())
        .function("shell_set_chrome", shell_set_chrome);
    let module = crate::account_confirmations_module::register(module);
    let module = crate::mail_module::register(module);
    let module = crate::cloud_account::register(module);
    let module = crate::cloud_email::register(module);
    let module = crate::cloud_pin_reset::register(module);
    let module = crate::client_handoff_module::register(module);
    let module = crate::client_session::register(module);
    let module = crate::tax_profile_module::register(module);
    let module = crate::screen_form_module::register(module);
    let module = crate::dashboard_module::register(module);
    let module = crate::legacy_import_module::register(module);
    let module = crate::owner_lock_module::register(module);
    let module = crate::room_session::register(module);
    // bir-shell appends its scroll exports (GPUI elements) after these.
    module
        .hook_functions(crate::client_scope::before, crate::client_scope::after)
        .declarations(format!(
            "{BASE_DECLARATIONS}{}{}{}{}{}{}{}{}{}{}{}{}{}",
            crate::account_confirmations_module::DECLARATIONS,
            crate::mail_module::DECLARATIONS,
            crate::cloud_account::DECLARATIONS,
            crate::cloud_email::DECLARATIONS,
            crate::cloud_pin_reset::DECLARATIONS,
            crate::client_handoff_module::DECLARATIONS,
            crate::client_session::DECLARATIONS,
            crate::tax_profile_module::DECLARATIONS,
            crate::screen_form_module::DECLARATIONS,
            crate::dashboard_module::DECLARATIONS,
            crate::legacy_import_module::DECLARATIONS,
            crate::owner_lock_module::DECLARATIONS,
            crate::room_session::DECLARATIONS,
        ))
}

/// TypeScript for the functions registered in this file. The tax-profile and
/// screen-form files append their own (`declarations` replaces, so `module`
/// concatenates them).
const BASE_DECLARATIONS: &str = r#"
export interface HotkeyPreset {
    value: string;
    label: string;
}
export interface SystemInfo {
    os: string;
    arch: string;
    app_version: string;
    database_path: string;
    data_dir: string;
    logs_dir: string;
    /** Null when no global show chord is stored. */
    global_hotkey: string | null;
    hotkey_presets: HotkeyPreset[];
    log_retention_days: number;
    log_retention_choices: number[];
    runtime: string;
}
export interface ProfileSummary {
    id: number;
    tin: string;
    full_name: string;
    rdo_code: string;
    email: string;
    taxpayer_type: string;
    is_vat_registered: boolean;
    is_archived: boolean;
    default_form_type: string;
    applicable_forms: string[];
}
export interface FormCatalogEntry {
    code: string;
    title: string;
    category: string;
    frequency: string;
    requires_employees: boolean;
    is_deprecated: boolean;
}
export function system_info(): SystemInfo;
/** Empty string clears the chord. An unknown key is refused. */
export function set_global_hotkey(combo: string): null;
/** Days of daily log files to keep. Out of range is refused. */
export function set_log_retention(days: number): null;

export interface UpdateStatus {
    /** idle, checking, downloading, ready, failed, up_to_date, available, or installing. */
    phase: string;
    /** The release that was found, or null. */
    version: string | null;
    /** A sentence for a failure or "already current", or null. */
    message: string | null;
    /** Whether a newer release downloads without asking. */
    auto_download: boolean;
    /** The version compiled into this binary. */
    current_version: string;
}
export function update_status(): UpdateStatus;
/** Replace this install with the verified download and relaunch. */
export function install_update(): null;
/** Hide the update prompt until the next check. */
export function dismiss_update(): null;
/** Look for a release now, and download it even when auto-download is off. */
export function check_for_updates(): null;
/** `auto_update_download`. Off is `0`; anything else leaves downloading on. */
export function set_auto_update_download(enabled: boolean): null;
export function list_profiles(): ProfileSummary[];
export function forms_catalog(): FormCatalogEntry[];
export function get_setting(key: string): string | null;
export function set_setting(key: string, value: string): null;

export interface AuthState {
    /** whether first-run setup has chosen Solo or Help desk; safe for a client to know. */
    setup_complete: boolean;
    /** null on a fresh install that has not chosen yet; null in a client session. */
    mode: "solo" | "helpdesk" | null;
    /** solo: the owner's TIN root; helpdesk: "000000000"; null if unset. */
    admin_root: string | null;
    /** solo: the owner taxpayer's PIN; helpdesk: the admin PIN setting. */
    has_admin_pin: boolean;
    has_admin_totp: boolean;
    has_recovery_key: boolean;
    /** Touch ID / account password (macOS) or Windows Hello can confirm the admin. */
    mac_login_available: boolean;
}
export interface ProfileAuth {
    has_pin: boolean;
    has_totp: boolean;
}
export interface TotpSecret {
    secret: string;
}
export interface RecoveryKey {
    /** Shown once, e.g. "7K3M-Q9TB-0XWD-H2RE"; only its hash is kept. */
    recovery_key: string;
}
export function profile_detail(tin: string): object;
export function save_profile(profile: object): object;
export function set_profile_archived(tin: string, archived: boolean): object;
export function delete_profile(tin: string): null;
/** Sets the PIN of the branch's taxpayer (one PIN per TIN root). */
export function set_profile_pin(tin: string, pin: string | null): null;
/** Sets the authenticator of the branch's taxpayer; setting needs a current code. */
export function set_profile_totp(tin: string, secret: string | null, token?: string): null;
export function auth_state(): AuthState;
/** PIN and authenticator of a taxpayer (TIN root), shared by every branch. */
export function taxpayer_auth(tin_root: string): ProfileAuth;
/** pin: exactly 4 digits, or null to clear. */
export function set_taxpayer_pin(tin_root: string, pin: string | null): null;
/** Set, change (`pin`) or clear (`null`) one client profile's PIN after the owner PIN in the same call matches. True means the write committed. */
export function set_client_pin(tin: string, pin: string | null, owner_pin: string): Promise<boolean>;
/** Set (with a current code from the app) or clear (null) a taxpayer's authenticator. */
export function set_taxpayer_totp(tin_root: string, secret: string | null, code?: string): null;
export function verify_taxpayer_pin(tin_root: string, pin: string): boolean;
export function verify_taxpayer_totp(tin_root: string, code: string): boolean;
/** Check a taxpayer PIN for sign-in and write the host's taxpayer sign-in record when it matches. */
export function sign_in_taxpayer_pin(tin_root: string, pin: string): boolean;
/** Check a taxpayer authenticator code for sign-in and write the host's taxpayer sign-in record when it matches. */
export function sign_in_taxpayer_totp(tin_root: string, code: string): boolean;
/** Check the admin PIN and, when it matches, write this taxpayer's host sign-in record for an admin override. */
export function open_taxpayer_with_admin_pin(tin_root: string, pin: string): boolean;
/** Check the admin authenticator code and, when it matches, write this taxpayer's host sign-in record for an admin override. */
export function open_taxpayer_with_admin_totp(tin_root: string, code: string): boolean;
/** solo: the owner taxpayer's PIN; helpdesk: the admin PIN. false when not set up. */
export function verify_admin_pin(pin: string): boolean;
export function verify_admin_totp(code: string): boolean;
/** Help desk refuses to clear the PIN while there is no admin authenticator. */
export function set_admin_pin(pin: string | null): null;
/** Setting needs a current code; help desk refuses to clear it while there is no admin PIN. */
export function set_admin_totp(secret: string | null, code?: string): null;
/** First launch, after creating the owner's taxpayer. Refused once set up. */
export function setup_solo(tin_root: string): null;
/** First launch for a help desk: admin PIN plus a new recovery key. Refused once set up. */
export function setup_helpdesk(pin: string): RecoveryKey;
/** Admin only: make this taxpayer the owner (solo), from solo or help desk. Needs the current admin PIN or code; the taxpayer needs a PIN or authenticator and an active branch. Help desk's admin PIN and authenticator are removed. Answers a new recovery key. */
export function change_owner(tin_root: string, pin: string | null, code: string | null): RecoveryKey;
/** Admin only: switch from solo to help desk with a new admin PIN. Needs the current admin PIN or code. Answers a new recovery key. */
export function change_to_helpdesk(pin: string | null, code: string | null, new_pin: string): RecoveryKey;
/** Replace the admin recovery key. Needs the app set up. */
export function create_recovery_key(): RecoveryKey;
/** Single use: true (and the key is forgotten) on a match; case, dashes and spaces ignored. */
export function use_recovery_key(key: string): boolean;
/** Touch ID / account password (Windows Hello on Windows); false elsewhere or when cancelled. */
export function mac_login(reason: string): Promise<boolean>;
/** Archive or unarchive every branch. Archiving the admin taxpayer is refused. */
export function set_taxpayer_archived(tin_root: string, archived: boolean): null;
/** Delete the taxpayer and every branch. Refused for the admin taxpayer. */
export function delete_taxpayer(tin_root: string): null;
export function generate_totp_secret(account: string): TotpSecret;
export function delete_setting(key: string): null;

export interface DraftSummary {
    id: number;
    tin: string;
    form_code: string;
    taxable_year: number;
    quarter: number | null;
    month: number | null;
    status: "Draft" | "Queued" | "Submitted" | "Confirmed" | "Paid";
    updated_at: string;
}
export function list_drafts(tin: string, year: number): DraftSummary[];
export function get_form_draft(tin: string, form_code: string, year: number, quarter: number | null): object | null;
export function save_form_draft(tin: string, form_code: string, year: number, quarter: number | null, status: string, data: object): number;
export function list_queued(): DraftSummary[];
export function queue_form_draft(tin: string, form_code: string, year: number, quarter: number | null): number;
export function cancel_queued(tin: string, form_code: string, year: number, quarter: number | null): null;
/** A queued return whose send has an unknown outcome (`send.stage` "needs_attention"): "received", the BIR's confirmation email came, makes it Submitted; "not_received" puts it back to Draft. `period` is 2551Q's quarter, 1601C's month, else the stored period (null is 0). Refused unless the return is waiting for this answer. */
export function resolve_unknown_send(tin: string, form_code: string, year: number, period: number | null, answer: "received" | "not_received"): null;
export interface TaxDeadline {
    id: number | null;
    form_type: string;
    due_date: string;
    description: string;
}
export function list_deadlines(): TaxDeadline[];
export interface ImportResult {
    kind: "database" | "profile" | "invalid" | "cancelled";
    restored?: number;
    kept_newer?: number;
    unmatched?: number;
    skipped_mid_send?: number;
    kept_tie?: number;
    kept_further_along?: number;
    kept_device_mid_send?: number;
    kept_file_undated?: number;
    undated?: number;
    queued_as_draft?: number;
    duplicates_merged?: number;
    profiles_refused?: number;
    profiles_merged?: number;
    profile_details_kept?: number;
    profile_details_filled?: number;
    unreadable_parts?: string[];
}
/** Import a profile or database archive under the host's open dialog. The page never passes a path — the host chooses the file. */
export function import_archive(): Promise<ImportResult>;
/** #523: Undo this import — the newest safety copy of the open room goes back exactly as the data was before the import; what is here now is kept as a copy first, so the undo can itself be undone. Refused while one of the account's returns is being sent. */
export function undo_last_import(): { kind: "undone" };
/** #523: how many import safety copies the open room's folder holds — the Undo control's visibility. */
export function import_safety_copy_status(): { copies: number };
export interface ExportResult {
    kind: "exported" | "cancelled";
    path?: string;
}
/** The taxpayer's profile archive under the host's save dialog. A taxpayer with a PIN needs it as `pin`; the page never passes a path — the host chooses the file. */
export function export_profile(tin: string, pin?: string | null): Promise<ExportResult>;
export interface PrintPreview {
    render_key: string;
    preview_key: string;
}
export interface BackgroundJob {
    kind: "job" | "submission";
    id: number | null;
    tin?: string;
    form_code?: string;
    taxable_year?: number;
    quarter?: number | null;
    month?: number | null;
    name: string;
    job_type: string;
    cron_expr: string | null;
    status: string;
    retries: number;
    last_run_at: string | null;
    next_run_at: string | null;
    created_at: string;
    output_log: string | null;
}
export function list_background_jobs(): BackgroundJob[];
export function delete_background_job(id: number): null;
export function archive_background_job(id: number): null;
export function purge_archived_jobs(): null;
export interface JobLogTail {
    file_name: string;
    lines: number;
    content: string;
}
export function job_log_tail(): JobLogTail;
/** A screen failure (`error` / `warn` / `info` / `debug`) for the Logs tab and the daily log file. Secrets are redacted. */
export function record_screen_log(level: string, message: string): null;
/** Next UI command from the gpui-agent host, or null when none is waiting. */
export function agent_take(): string | null;
/** Pick up filings an assistant queued on the account server. Null when there is nothing to say. */
export function pull_device_filings(): { message: string; icon: string } | null;
/** True once the main window is up. False through the gate, first launch, and sign-in. */
export function shell_set_chrome(open: boolean): null;
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use bir_core::profile::{PROFILE_CREDENTIAL_KEYS, TaxpayerType};
    use bir_core::tax_profile::{BranchFacts, NewTaxpayer};
    use gpui_shell::HostArguments;

    const TIN: &str = "12345678800000";

    /// #962: finishing the worker from one of its own runtime tasks must hand the runtime
    /// drop off that task. Inside the task the old shape waits out the shutdown timeout.
    #[test]
    fn finishing_a_worker_inside_its_own_runtime_does_not_wait_for_the_drop() {
        if crate::test_isolation::isolate() {
            return;
        }
        let runtime = submission_worker_runtime_builder().build().unwrap();
        let stop = bir_core::background_cron::CronStop::new();
        let (finished_tx, finished) = std::sync::mpsc::channel();
        let loop_stop = stop.clone();
        let (loop_started_tx, loop_started_rx) = std::sync::mpsc::channel();
        runtime.spawn(async move {
            let _ = loop_started_tx.send(());
            while !loop_stop.is_stopped() {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            let _ = finished_tx.send(());
        });
        let (worker_tx, worker_rx) = std::sync::mpsc::channel();
        let (elapsed_tx, elapsed_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        runtime.spawn(async move {
            let worker = worker_rx.recv().unwrap();
            let started = std::time::Instant::now();
            finish_taken_submission_worker(worker, move || {
                let _ = done_tx.send(());
            });
            let _ = elapsed_tx.send(started.elapsed());
        });
        let worker = SubmissionWorker {
            engine: this_engine(),
            stop,
            runtime,
            finished,
        };
        loop_started_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("the worker loop started");
        let finish_started = std::time::Instant::now();
        worker_tx.send(TakenWorker::Taken(worker)).unwrap();
        let elapsed = elapsed_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("the close task answered");
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "the in-task close stalled: {elapsed:?}"
        );
        done_rx
            .recv_timeout(std::time::Duration::from_secs(7))
            .expect("the handed-off worker finish completed");
        let finish_elapsed = finish_started.elapsed();
        assert!(
            finish_elapsed < std::time::Duration::from_secs(4),
            "the worker finish still held the room for the shutdown timeout: {finish_elapsed:?}"
        );
    }

    /// AL1/e: the production rooms-mode RoomSource carries the owner and epoch of the same
    /// snapshot as the room Arc. A session change immediately after that snapshot changes nothing
    /// in the tick; if owner or epoch were read again afterwards this test turns red.
    #[test]
    fn room_source_carries_one_snapshots_owner_and_epoch() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        let before = crate::session::snapshot();
        let source = session_room_source();
        ROOM_SOURCE_AFTER_SNAPSHOT.lock().unwrap().insert(
            before.epoch,
            Box::new(|| {
                crate::session::reset_for_tests();
            }),
        );
        let tick = source().expect("the snapshot's open room makes a tick");
        assert_eq!(tick.epoch, before.epoch, "the epoch was read again");
        assert_eq!(
            tick.owner.map(|owner| owner.user_id).as_deref(),
            Some("user-a"),
            "the owner was read again"
        );
        assert_eq!(tick.key, "legacy");
        crate::session::reset_for_tests();
        bir_core::platform::set_device_dir_override(None);
    }

    /// The app's production room source marks a registered practice room, and the queue worker
    /// refuses its send before the test transport even though the process-wide practice flag was
    /// never set. This is the state the first owner PIN now leaves on disk.
    #[test]
    fn app_room_source_refuses_a_registered_practice_room_before_transport() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::forms::{FilingStatus, form_2551q::Item13Election};
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        let folder = tempfile::tempdir().unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::session::reset_for_tests();
                bir_core::platform::set_device_dir_override(None);
                bir_core::transport::set_practice_account(false);
                bir_core::background_cron::set_submission_paused(true);
                bir_core::background_cron::use_token_fetching_transport(false);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::here();
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let server = "http://localhost:3008";
        let user = "practice-user";
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: server.to_owned(),
            access_token: "access-practice-user".to_owned(),
            refresh_token: "refresh-practice-user".to_owned(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: true,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        bir_core::transport::set_practice_account(false);
        let room = room_id_for(server, user);
        bir_core::rooms::forget_ephemeral_device_store();
        let store = DeviceStore::open(&layout).unwrap();
        layout.create_room_dir(&room).unwrap();
        store
            .add_room(&RoomRecord {
                room_id: room.clone(),
                origin: server.to_owned(),
                user_id: user.to_owned(),
                email: Some("practice-user@example.test".to_owned()),
                created_at: "2026-12-06T00:00:00+00:00".to_owned(),
                from_legacy: false,
                practice: true,
            })
            .unwrap();
        let claimant = bir_core::legacy_claim::Claimant {
            server_url: server.to_owned(),
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            practice: true,
        };
        let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
            .unwrap()
            .start(&claimant);
        let (db, _) = crate::session::open_room_in_place_for_test_with_practice(
            &layout,
            room,
            user.to_owned(),
            server.to_owned(),
            true,
        )
        .unwrap();
        crate::account_gate::set_unlocked(true);
        bir_core::background_cron::set_submission_paused(false);
        let mut profile = demo_profile();
        profile
            .tax_elections
            .push(bir_core::profile::TaxElectionHistory {
                taxable_year: 2024,
                election: bir_core::profile::IncomeTaxElection::GraduatedUnspecified,
                elected_at: chrono::NaiveDateTime::default(),
                source_form: "2551Qv2018".to_string(),
            });
        profile.ensure_profile_version_ledger();
        let queued_tin = profile.tin.full();
        {
            let guard = db.lock().unwrap();
            guard.save_profile(profile.clone()).unwrap();
            let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_effective_profile(
                &profile, 2024, 1,
            );
            draft.item_13_election = Item13Election::Graduated;
            draft.transition_to_queued().unwrap();
            guard.save_queued_2551q_draft_and_election(&draft).unwrap();
        }
        let source = session_room_source();
        let via = bir_core::rooms::device_store_here()
            .with(false, |store| store.room(&room_id_for(server, user)))
            .unwrap()
            .flatten();
        assert!(
            via.is_some_and(|record| record.practice),
            "device_store_here lost the practice row"
        );
        assert!(
            source().is_some(),
            "the app's registered practice room has no worker tick"
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let stop = bir_core::background_cron::CronStop::new();
            let worker = tokio::spawn(bir_core::background_cron::run_cron_jobs(
                source,
                stop.clone(),
            ));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let final_draft = loop {
                let draft = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued_tin, 2024, 1)
                    .unwrap()
                    .unwrap();
                assert_ne!(
                    draft.status,
                    FilingStatus::Submitted,
                    "the app's registered practice room reached the submission path"
                );
                if draft.status == FilingStatus::Draft {
                    break draft;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the app practice refusal did not return the return to Draft: {:?}",
                    draft.status
                );
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            };
            assert_eq!(
                final_draft.last_error.as_deref(),
                Some(
                    "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
                )
            );
            assert!(final_draft.submitted_payload.is_none());
            assert_eq!(
                bir_core::background_cron::token_transport_counts(),
                (0, 0),
                "the app practice refusal still reached the test transport"
            );
            stop.stop();
            worker.await.unwrap();
        });
    }

    /// The app's production room source refuses a practice account before the test transport even
    /// when its room row carries no practice mark and the process-wide practice flag was never set.
    #[test]
    fn app_room_source_refuses_a_practice_account_before_transport_without_the_row() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::forms::{FilingStatus, form_2551q::Item13Election};
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        let folder = tempfile::tempdir().unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::session::reset_for_tests();
                bir_core::platform::set_device_dir_override(None);
                bir_core::transport::set_practice_account(false);
                bir_core::background_cron::set_submission_paused(true);
                bir_core::background_cron::use_token_fetching_transport(false);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::here();
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let server = "http://localhost:3008";
        let user = "practice-user";
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: server.to_owned(),
            access_token: "access-practice-user".to_owned(),
            refresh_token: "refresh-practice-user".to_owned(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: true,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        bir_core::transport::set_practice_account(false);
        let room = room_id_for(server, user);
        bir_core::rooms::forget_ephemeral_device_store();
        let store = DeviceStore::open(&layout).unwrap();
        layout.create_room_dir(&room).unwrap();
        store
            .add_room(&RoomRecord {
                room_id: room.clone(),
                origin: server.to_owned(),
                user_id: user.to_owned(),
                email: Some("practice-user@example.test".to_owned()),
                created_at: "2026-12-06T00:00:00+00:00".to_owned(),
                from_legacy: false,
                practice: false,
            })
            .unwrap();
        let claimant = bir_core::legacy_claim::Claimant {
            server_url: server.to_owned(),
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            practice: true,
        };
        let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
            .unwrap()
            .start(&claimant);
        let (db, _) = crate::session::open_room_in_place_for_test_with_practice(
            &layout,
            room,
            user.to_owned(),
            server.to_owned(),
            true,
        )
        .unwrap();
        crate::account_gate::set_unlocked(true);
        bir_core::background_cron::set_submission_paused(false);
        let mut profile = demo_profile();
        profile
            .tax_elections
            .push(bir_core::profile::TaxElectionHistory {
                taxable_year: 2024,
                election: bir_core::profile::IncomeTaxElection::GraduatedUnspecified,
                elected_at: chrono::NaiveDateTime::default(),
                source_form: "2551Qv2018".to_string(),
            });
        profile.ensure_profile_version_ledger();
        let queued_tin = profile.tin.full();
        {
            let guard = db.lock().unwrap();
            guard.save_profile(profile.clone()).unwrap();
            let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_effective_profile(
                &profile, 2024, 1,
            );
            draft.item_13_election = Item13Election::Graduated;
            draft.transition_to_queued().unwrap();
            guard.save_queued_2551q_draft_and_election(&draft).unwrap();
        }
        let source = session_room_source();
        assert!(
            source().is_some(),
            "the practice account's room has no worker tick"
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let stop = bir_core::background_cron::CronStop::new();
            let worker = tokio::spawn(bir_core::background_cron::run_cron_jobs(
                source,
                stop.clone(),
            ));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let final_draft = loop {
                let draft = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued_tin, 2024, 1)
                    .unwrap()
                    .unwrap();
                assert_ne!(
                    draft.status,
                    FilingStatus::Submitted,
                    "a practice account reached the submission path"
                );
                if draft.status == FilingStatus::Draft {
                    break draft;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the app practice refusal did not return the return to Draft: {:?}",
                    draft.status
                );
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            };
            assert_eq!(
                final_draft.last_error.as_deref(),
                Some(
                    "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
                )
            );
            assert!(final_draft.submitted_payload.is_none());
            assert_eq!(
                bir_core::background_cron::token_transport_counts(),
                (0, 0),
                "the app practice refusal still reached the test transport"
            );
            stop.stop();
            worker.await.unwrap();
        });
    }

    /// When the account store cannot be read, the account's status is unknown rather than
    /// not-practice: the room row's mark remains the fail-closed decision.
    #[test]
    fn app_room_source_lets_the_row_decide_when_account_status_is_unreadable() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        let folder = tempfile::tempdir().unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::session::reset_for_tests();
                bir_core::platform::set_device_dir_override(None);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = Layout::here();
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let server = "http://localhost:3008";
        let user = "practice-user";
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: server.to_owned(),
            access_token: "access-practice-user".to_owned(),
            refresh_token: "refresh-practice-user".to_owned(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        let room = room_id_for(server, user);
        bir_core::rooms::forget_ephemeral_device_store();
        let store = DeviceStore::open(&layout).unwrap();
        layout.create_room_dir(&room).unwrap();
        store
            .add_room(&RoomRecord {
                room_id: room.clone(),
                origin: server.to_owned(),
                user_id: user.to_owned(),
                email: Some("practice-user@example.test".to_owned()),
                created_at: "2026-12-06T00:00:00+00:00".to_owned(),
                from_legacy: false,
                practice: true,
            })
            .unwrap();
        let claimant = bir_core::legacy_claim::Claimant {
            server_url: server.to_owned(),
            user_id: user.to_owned(),
            email: Some("practice-user@example.test".to_owned()),
            practice: true,
        };
        let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
            .unwrap()
            .start(&claimant);
        let (_db, _) = crate::session::open_room_in_place_for_test_with_practice(
            &layout,
            room,
            user.to_owned(),
            server.to_owned(),
            true,
        )
        .unwrap();
        std::fs::write(
            layout.device_dir().join("buwiz-cloud-account.json"),
            b"not json",
        )
        .unwrap();
        let source = session_room_source();
        let tick = source().expect("the open room has a worker tick");
        assert!(
            tick.practice,
            "an unreadable account status beat the practice row"
        );
    }

    #[test]
    fn locked_state_refuses_data_verbs() {
        if crate::test_isolation::isolate() {
            return;
        }
        crate::account_gate::force_locked(|| {
            let error = list_profiles().expect_err("profiles are filing data");
            assert_eq!(error.message(), crate::account_gate::LOCKED_MESSAGE);
            let error = auth_state().expect_err("auth state names taxpayers");
            assert_eq!(error.message(), crate::account_gate::LOCKED_MESSAGE);
            let error = with_database(|_| Ok(())).expect_err("database is locked");
            assert_eq!(error.message(), crate::account_gate::LOCKED_MESSAGE);
            let error = agent_take().expect_err("agent commands are tools");
            assert_eq!(error.message(), crate::account_gate::LOCKED_MESSAGE);
            assert!(system_info().is_ok());
        });
    }

    fn setup() {
        use_ephemeral_database();
        with_database(|db| {
            db.create_taxpayer(NewTaxpayer {
                tin_root: "123456788".into(),
                name: "Example Trading Corp".into(),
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
            .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    fn account_row_with_confirmation(
        confirmation_email: Option<&str>,
    ) -> bir_core::bir_submit::AccountTin {
        bir_core::bir_submit::AccountTin {
            id: "claim-2551q".into(),
            key: bir_core::bir_submit::TinKey::parse(TIN).unwrap(),
            registered_name: "Example Trading Corp".into(),
            status: bir_core::bir_submit::TinStatus::Approved,
            can_send: true,
            next: bir_core::bir_submit::Next::Send,
            message: None,
            test_only: false,
            reasons: Vec::new(),
            note: None,
            action_url: None,
            owned_elsewhere: false,
            access_request: None,
            shared: None,
            details: None,
            details_version: None,
            details_updated_at: None,
            confirmation_email: confirmation_email.map(str::to_owned),
            copy: None,
        }
    }

    fn file_shared_row_with_confirmation(
        confirmation_email: Option<&str>,
    ) -> bir_core::bir_submit::AccountTin {
        let mut row = account_row_with_confirmation(confirmation_email);
        row.shared = Some(bir_core::bir_submit::tins::SharedAccess {
            role: bir_core::bir_submit::tins::ShareRole::File,
            since: Some(1),
        });
        row
    }

    /// Save a queueable 2551Q whose email box carries `email` with edit
    /// provenance. The lent row is present first, so the loss paths have
    /// something to retire.
    fn save_2551q_with_email_and_row(email: &str, row: bir_core::bir_submit::AccountTin) {
        with_database(|db| {
            db.set_year_facts(
                TIN,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    eopt_tier: Some(Some(bir_core::profile::EoptTier::Micro)),
                    is_government_withholding_entity: Some(Some(false)),
                    ..Default::default()
                },
            )
            .map_err(db_error)?;
            bir_core::account_profile_sync::sync_account_profiles(db, std::slice::from_ref(&row))
                .map_err(db_error)?;
            let profile = db
                .get_profile(TIN)
                .map_err(db_error)?
                .ok_or_else(|| HostError::new("profile missing"))?;
            let mut draft =
                bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 1);
            draft.item_13_election = bir_core::forms::form_2551q::Item13Election::NotApplicable;
            draft.schedule_1[0].taxable_amount = 1_000.0;
            draft.recompute(None);
            draft.email = email.into();
            draft.profile_edits = vec!["txtEmail#occurrence-1".into()];
            db.save_2551q_draft(&draft).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
    }

    fn save_2551q_with_email(email: &str) {
        save_2551q_with_email_and_row(
            email,
            account_row_with_confirmation(Some("123456788@buwiz.com")),
        );
    }

    fn save_file_shared_2551q_with_email(email: &str) {
        save_2551q_with_email_and_row(
            email,
            file_shared_row_with_confirmation(Some("123456788@buwiz.com")),
        );
    }

    fn save_typed_2551q_draft() {
        save_2551q_with_email("filings@example.com");
    }

    fn queue_saved_2551q() -> String {
        queue_form_draft(&args(vec![
            s(TIN),
            s("2551Q"),
            HostValue::Number(2026.0),
            HostValue::Number(1.0),
        ]))
        .unwrap_or_else(|error| panic!("2551Q queues: {}", error.message()));
        with_database(|db| {
            db.get_2551q_draft(TIN, 2026, 1)
                .map_err(db_error)?
                .map(|draft| draft.email)
                .ok_or_else(|| HostError::new("queued 2551Q missing"))
        })
        .unwrap()
    }

    /// A grant loss must not make a typed email look profile-derived either:
    /// the row is gone at the next account read, and Queue still keeps it.
    #[test]
    fn grant_loss_then_queue_keeps_a_typed_2551q_email() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        save_typed_2551q_draft();
        with_database(|db| {
            bir_core::account_profile_sync::sync_account_profiles(db, &[]).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        assert_eq!(queue_saved_2551q(), "filings@example.com");
    }

    /// A carried row that stops lending its address — here a file grant
    /// re-roled to view, whose row no longer carries the confirmation
    /// address — retires the stale lent value's provenance too. Queue then
    /// falls back to the profile's own email instead of filing through the
    /// address the row no longer lends.
    #[test]
    fn view_role_then_queue_replaces_a_stale_own_lent_2551q_email() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        save_file_shared_2551q_with_email("123456788@buwiz.com");
        with_database(|db| {
            let mut view_row = account_row_with_confirmation(None);
            view_row.shared = Some(bir_core::bir_submit::tins::SharedAccess {
                role: bir_core::bir_submit::tins::ShareRole::View,
                since: Some(2),
            });
            bir_core::account_profile_sync::sync_account_profiles(db, &[view_row])
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        assert_eq!(queue_saved_2551q(), "office@example.com");
    }

    /// Queue a saved 1601C whose email is a nine-digit Buwiz address, with the
    /// screen's email edit provenance present or absent as `edited` says, and
    /// return the email the queued row carries.
    fn queued_1601c_email(edited: bool) -> String {
        setup();
        with_database(|db| {
            db.set_year_facts(
                TIN,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    eopt_tier: Some(Some(bir_core::profile::EoptTier::Micro)),
                    is_government_withholding_entity: Some(Some(false)),
                    ..Default::default()
                },
            )
            .map_err(db_error)?;
            let profile = db.get_profile(TIN).unwrap().unwrap();
            let mut draft = bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, 3);
            draft.any_taxes_withheld = false;
            draft.email_address = "987654321@buwiz.com".into();
            if edited {
                draft.profile_edits = vec!["txtEmail".into()];
            }
            db.save_1601c_draft(&draft).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        queue_form_draft(&args(vec![
            s(TIN),
            s("1601C"),
            HostValue::Number(2026.0),
            HostValue::Number(3.0),
        ]))
        .unwrap_or_else(|error| panic!("1601C queues: {}", error.message()));
        with_database(|db| {
            db.get_1601c_draft(TIN, 2026, 3)
                .map_err(db_error)?
                .map(|draft| draft.email_address)
                .ok_or_else(|| HostError::new("queued 1601C missing"))
        })
        .unwrap()
    }

    /// A different TIN root's Buwiz address typed into the return's email box
    /// is the filer's value: Queue does not silently replace it.
    #[test]
    fn queueing_a_1601c_keeps_an_edited_other_root_buwiz_address() {
        if crate::test_isolation::isolate() {
            return;
        }
        assert_eq!(queued_1601c_email(true), "987654321@buwiz.com");
    }

    /// The same address without the return's edit provenance is a stale
    /// profile-derived value and still re-resolves to the person's own email.
    #[test]
    fn queueing_a_1601c_replaces_an_unedited_stale_buwiz_address() {
        if crate::test_isolation::isolate() {
            return;
        }
        assert_eq!(queued_1601c_email(false), "office@example.com");
    }

    /// Moving the TIN retires only the email box's edit provenance: a lent
    /// address typed for the old root follows the moved row, while the other
    /// typed profile boxes still keep theirs.
    #[test]
    fn moving_a_tin_clears_only_email_provenance_and_queue_uses_the_new_rows_address() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let moved_tin = "12345678900000";
        with_database(|db| {
            db.set_year_facts(
                TIN,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    eopt_tier: Some(Some(bir_core::profile::EoptTier::Micro)),
                    is_government_withholding_entity: Some(Some(false)),
                    ..Default::default()
                },
            )
            .map_err(db_error)?;
            let profile = db.get_profile(TIN).unwrap().unwrap();
            let mut draft = bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, 3);
            draft.any_taxes_withheld = false;
            draft.email_address = "123456788@buwiz.com".into();
            draft.profile_edits = vec!["txtEmail".into(), "frm1601c:txtRDOCode".into()];
            db.save_1601c_draft(&draft).map_err(db_error)?;
            db.move_taxpayer_tin("123456788", "123456789")
                .map_err(db_error)?;
            let mut moved_profile = db
                .get_profile(moved_tin)
                .map_err(db_error)?
                .ok_or_else(|| HostError::new("moved profile missing"))?;
            moved_profile.confirmation_email = Some("123456789@buwiz.com".into());
            db.save_profile(moved_profile).map_err(db_error)?;
            Ok(())
        })
        .unwrap();

        queue_form_draft(&args(vec![
            s(moved_tin),
            s("1601C"),
            HostValue::Number(2026.0),
            HostValue::Number(3.0),
        ]))
        .unwrap_or_else(|error| panic!("moved 1601C queues: {}", error.message()));
        with_database(|db| {
            let draft = db
                .get_1601c_draft(moved_tin, 2026, 3)
                .map_err(db_error)?
                .ok_or_else(|| HostError::new("queued moved 1601C missing"))?;
            assert_eq!(draft.email_address, "123456789@buwiz.com");
            assert_eq!(draft.profile_edits, vec!["frm1601c:txtRDOCode".to_string()]);
            Ok(())
        })
        .unwrap();
    }

    /// 2307 is a certificate handed to the payee and never filed with the BIR:
    /// every filing entry point a form code can reach refuses it with the
    /// certificate's own reason, never the "not yet" wording of the other forms.
    #[test]
    fn every_filing_entry_point_refuses_2307_with_the_certificate_reason() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let host = module();
        let reason = bir_core::forms::form_2307::NEVER_FILED_REASON;
        for (name, arguments) in [
            (
                "queue_form_draft",
                args(vec![
                    s("12345678800000"),
                    s("2307"),
                    HostValue::Number(2026.0),
                    HostValue::Number(1.0),
                ]),
            ),
            (
                "cancel_queued",
                args(vec![
                    s("12345678800000"),
                    s("2307"),
                    HostValue::Number(2026.0),
                    HostValue::Number(1.0),
                ]),
            ),
        ] {
            let error = host.call(name, &arguments).unwrap_err();
            assert_eq!(error.message(), reason, "{name}");
        }
    }

    /// An amendment is a new send generation even when its filename is the original's.
    /// The original's confirmation mail is evidence of the original send, never a receipt
    /// page for the amendment that has no receipt of its own yet.
    #[test]
    fn an_amendments_print_page_does_not_show_the_originals_receipt() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let profile = demo_profile();
        let tin = profile.tin.full();
        let filename = "00012345300000-2551Qv2018-122026Q1.xml";
        let mut draft =
            bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 1);
        draft.is_amended = true;
        draft.status = bir_core::forms::FilingStatus::Submitted;
        draft.submission_filename = Some(filename.to_string());
        draft.submitted_at = Some("2026-06-02T15:00:00+08:00".to_string());
        let mut authorization = bir_core::filing_queue::QueueAuthorization::new(
            "2551Q",
            tin.clone(),
            draft.period_code(),
            bir_core::filing_queue::QueueAuthSource::Gui,
        );
        authorization.authorized_at = "2026-06-02T14:59:00+08:00".to_string();
        draft.queue_authorization = Some(authorization);
        let draft_json = serde_json::to_string(&draft).unwrap();

        with_database(|db| {
            db.conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, status, data_json, updated_at)
                     VALUES (?1, '2551Q', 2026, 1, 'Submitted', ?2, '2026-06-02 15:00:00')",
                    (&tin, &draft_json),
                )
                .map_err(db_error)?;
            let receipt = bir_core::receipt::BirReceiptConfirmation {
                filename: filename.to_string(),
                date_received: chrono::NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
                time_received: chrono::NaiveTime::from_hms_opt(15, 1, 0).unwrap(),
                source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
                raw_text: "the original send's receipt".to_string(),
                raw_html: None,
            };
            db.save_submission_receipt_with_email_date(&receipt, None)
                .map_err(db_error)?;
            let (_, page, _, _) = print_fields(db, &tin, "2551Q", 2026, Some(1))?;
            assert!(
                page.is_none(),
                "the amendment must not print the original send's receipt"
            );

            let amendment_receipt = bir_core::receipt::BirReceiptConfirmation {
                filename: filename.to_string(),
                date_received: chrono::NaiveDate::from_ymd_opt(2026, 6, 2).unwrap(),
                time_received: chrono::NaiveTime::from_hms_opt(15, 5, 0).unwrap(),
                source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
                raw_text: "the amendment's own receipt".to_string(),
                raw_html: None,
            };
            db.save_submission_receipt_with_email_date(&amendment_receipt, None)
                .map_err(db_error)?;
            let (_, page, _, _) = print_fields(db, &tin, "2551Q", 2026, Some(1))?;
            assert_eq!(
                page.map(|page| page.body_text).as_deref(),
                Some("the amendment's own receipt"),
                "a receipt of this amendment generation still prints"
            );
            Ok(())
        })
        .unwrap();
    }

    /// A return confirmed through the Buwiz account has a receipt without a mail of its own. Its receipt page is
    /// made from the BIR's mail once that mail is on this device; until then, and for a mail without words, the
    /// print has no page that could pass for one.
    #[test]
    fn an_account_confirmed_return_prints_a_receipt_page_only_from_the_birs_mail() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let profile = demo_profile();
        let tin = profile.tin.full();
        let mut draft =
            bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 1);
        draft.email = "000123453@buwiz.com".to_string();
        draft.status = bir_core::forms::FilingStatus::Submitted;
        draft.submission_filename =
            Some("00012345300000-2551Qv2018-122026Q1#000123453@buwiz.com#.xml".to_string());
        draft.submitted_at = Some("2026-06-02T15:00:00+08:00".to_string());
        draft.relay_ticket_jti = Some("ticket-1".to_string());
        let draft_json = serde_json::to_string(&draft).unwrap();
        let at = |time: &str| {
            chrono::DateTime::parse_from_rfc3339(time)
                .unwrap()
                .timestamp()
        };
        let confirmation = bir_core::bir_submit::BirConfirmation {
            id: "confirmation-1".into(),
            profile_id: "profile-row".into(),
            tin: "000-123-453-00000".into(),
            file_name: Some("00012345300000-2551Qv2018-122026Q1.xml".into()),
            form_type: Some("2551Qv2018".into()),
            period: Some("122026Q1".into()),
            bir_received_at: Some(at("2026-06-02T15:05:00+08:00")),
            received_at: at("2026-06-02T15:08:00+08:00"),
            stored_at: at("2026-06-02T15:08:10+08:00"),
            size_bytes: 600,
            ticket: Some("ticket-1".into()),
            sent_through_share: false,
            access: bir_core::bir_submit::MailAccess::Own,
            test: false,
            is_new: false,
        };
        let mail = concat!(
            "From: BIR <ebirforms-noreply@bir.gov.ph>\r\n",
            "To: 000123453@buwiz.com\r\n",
            "Subject: Tax Return Receipt Confirmation\r\n",
            "Date: Tue, 02 Jun 2026 15:06:00 +0800\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "This confirms receipt of your submission with the following details subject to validation by BIR:\r\n",
            "\r\n",
            "File name: 00012345300000-2551Qv2018-122026Q1.xml\r\n",
            "Date received by BIR: 2 June 2026\r\n",
            "Time received by BIR: 03:05 PM\r\n",
        );

        with_database(|db| {
            db.conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, status, data_json, updated_at)
                     VALUES (?1, '2551Q', 2026, 1, 'Submitted', ?2, '2026-06-02 15:00:00')",
                    (&tin, &draft_json),
                )
                .map_err(db_error)?;
            db.insert_account_confirmation("server", "account", &confirmation)
                .map_err(db_error)?;
            let report =
                bir_core::confirmations::match_account_confirmations(db, "server", "account")
                    .map_err(db_error)?;
            assert_eq!(report.confirmed, 1);
            let confirmed = db
                .get_2551q_draft(&tin, 2026, 1)
                .map_err(db_error)?
                .ok_or_else(|| HostError::new("confirmed 2551Q missing"))?;
            assert!(confirmed.receipt_id.is_some());

            let page = || {
                let page = receipt_page_for_send(
                    db,
                    confirmed.receipt_id,
                    confirmed.submission_filename.as_deref(),
                    confirmed.confirmed_at.as_deref(),
                    None,
                    confirmed.submitted_at.as_deref(),
                    &confirmed.email,
                );
                assert_eq!(
                    page,
                    receipt_page(
                        db,
                        confirmed.receipt_id,
                        confirmed.submission_filename.as_deref(),
                        confirmed.confirmed_at.as_deref(),
                        &confirmed.email,
                    ),
                    "the app's own print looks the page up the same way"
                );
                page
            };
            assert_eq!(page(), None, "the BIR's mail is not on this device");

            db.store_account_confirmation_raw(
                "server",
                "account",
                "confirmation-1",
                mail.as_bytes(),
            )
            .map_err(db_error)?;
            let printed = page().expect("the BIR's mail is on this device");
            assert_eq!(printed.subject, "Tax Return Receipt Confirmation");
            assert_eq!(printed.from, "ebirforms-noreply@bir.gov.ph");
            assert_eq!(printed.to, "000123453@buwiz.com");
            assert_eq!(printed.received_at, "2 June 2026, 03:05 PM");
            assert!(printed.email_received_at.is_some());
            assert_eq!(
                printed.email_received_at,
                bir_core::receipt::display_email_received_at("2026-06-02T15:06:00+08:00"),
                "the mail's own date"
            );
            assert_eq!(printed.authentication_line, None);
            assert_eq!(
                receipt_page(
                    db,
                    confirmed.receipt_id,
                    Some("00098765400000-2551Qv2018-122026Q1#000987654@buwiz.com#.xml"),
                    confirmed.confirmed_at.as_deref(),
                    "000987654@buwiz.com",
                ),
                None,
                "a return that names another return's receipt by number prints none of it"
            );
            let words = mail.split_once("\r\n\r\n").expect("the mail's body").1;
            assert_eq!(
                printed.body_text.replace("\r\n", "\n"),
                words.replace("\r\n", "\n")
            );
            assert!(
                printed
                    .body_html
                    .as_deref()
                    .is_some_and(|html| html.contains("Time received by BIR: 03:05 PM")),
                "{:?}",
                printed.body_html
            );

            db.conn_for_tests()
                .execute(
                    "UPDATE account_confirmations SET raw_mail = ?1",
                    [b"Subject: Tax Return Receipt Confirmation\r\n\r\n".as_slice()],
                )
                .map_err(db_error)?;
            assert_eq!(page(), None, "a mail without words makes no page");
            Ok(())
        })
        .unwrap();
    }

    /// F10: the export's default name carries no TIN — no digit run longer than the date's eight (and the date is
    /// not a TIN's 9/12/14).
    #[test]
    fn the_profile_export_name_has_no_tin() {
        if crate::test_isolation::isolate() {
            return;
        }
        let name = profile_export_name();
        assert!(name.starts_with("BIR_Profile_"), "{name}");
        assert!(name.ends_with(".zip"), "{name}");
        for run in name.split(|c: char| !c.is_ascii_digit()) {
            assert!(
                run.len() != 9 && run.len() != 12 && run.len() != 14,
                "TIN-shaped digits in {name}"
            );
        }
    }

    #[test]
    fn print_preview_title_is_the_form_number_only() {
        if crate::test_isolation::isolate() {
            return;
        }
        // So that whichever of #629 and #502 merges second fails loudly if a profile name comes back.
        assert_eq!(print_preview_title("2551Q"), "BIR Form 2551Q");
        assert_eq!(print_preview_title("1701Q"), "BIR Form 1701Q");
        assert!(!print_preview_title("2551Q").contains("Example"));
    }

    #[test]
    fn write_preview_private_refuses_an_existing_name() {
        if crate::test_isolation::isolate() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("bir-preview-test-{}", preview_unique_name()));
        preview_private_dir(&dir).unwrap();
        let path = dir.join("one.html");
        write_preview_private(&path, b"a").unwrap();
        write_preview_private(&path, b"b")
            .expect_err("an exclusive create never follows or replaces");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(
                std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_preview_writes_no_html_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        let root = bir_core::platform::print_previews_dir();
        let before = root.exists();
        let slug = print_slug_for("2551Q").expect("2551Q print sheet");
        let opened = open_print_preview(
            slug,
            "2551Q",
            2026,
            "draft-test",
            &std::collections::BTreeMap::new(),
            None,
            false,
        )
        .expect("preview");
        let render_key = opened
            .get("render_key")
            .and_then(HostValue::as_str)
            .expect("render key");
        assert!(render_key.starts_with("print-state-v1:"), "{render_key}");
        assert!(opened.get("path").is_none(), "no file path is exposed");
        assert_eq!(
            root.exists(),
            before,
            "opening the preview wrote or removed a filesystem artifact"
        );
    }

    fn args(values: Vec<HostValue>) -> HostArguments {
        HostArguments::new(values)
    }

    /// The three storage shapes `resolve_unknown_send` handles, each with a
    /// period of its own, and the key its reason is kept under.
    const SHAPES: [(&str, i64, &str); 3] = [
        ("2551Q", 1, "last_error"),
        ("1601C", 2, "submission_error"),
        ("0619E", 3, "submission_error"),
    ];
    const RESOLVE_YEAR: u16 = 2024;

    /// A saved Draft of `code`, its row turned into `status` with `set` written
    /// into the stored JSON (as the worker writes them). Returns the row id.
    fn stored_return(
        code: &str,
        period: i64,
        status: &str,
        set: &[(&str, serde_json::Value)],
    ) -> i64 {
        with_database(|db| {
            let profile = db.get_profile(TIN).unwrap().unwrap();
            let id = match code {
                "2551Q" => db.save_2551q_draft(
                    &bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(
                        &profile,
                        RESOLVE_YEAR,
                        period as u8,
                    ),
                ),
                "1601C" => db.save_1601c_draft(&bir_core::forms::Form1601CDraft::new_from_profile(
                    &profile,
                    RESOLVE_YEAR,
                    period as u8,
                )),
                _ => db.save_queueable_draft(
                    &bir_core::forms::form_0619e::Form0619EDraft::new_from_profile(
                        &profile,
                        RESOLVE_YEAR,
                        period as u8,
                    ),
                ),
            }
            .unwrap();
            let raw: String = db
                .conn_for_tests()
                .query_row(
                    "SELECT data_json FROM form_drafts WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .unwrap();
            let mut stored: serde_json::Value = serde_json::from_str(&raw).unwrap();
            stored["status"] = serde_json::json!(status);
            for (key, value) in set {
                stored[*key] = value.clone();
            }
            db.conn_for_tests()
                .execute(
                    "UPDATE form_drafts SET status = ?1, data_json = ?2 WHERE id = ?3",
                    (status, serde_json::to_string(&stored).unwrap(), id),
                )
                .unwrap();
            Ok(id)
        })
        .unwrap()
    }

    /// A Queued return whose send ended with an unknown outcome, as the worker leaves it.
    fn unknown_outcome(code: &str, period: i64, reason_key: &str) -> i64 {
        stored_return(
            code,
            period,
            "Queued",
            &[
                ("submission_claim_token", serde_json::json!("worker-token")),
                (
                    "submission_claimed_at",
                    serde_json::json!("2024-04-10T01:00:00+00:00"),
                ),
                (
                    "submission_claim_lease_until",
                    serde_json::json!("2024-04-10T01:10:00+00:00"),
                ),
                (
                    "submission_put_started_at",
                    serde_json::json!("2024-04-10T01:00:01+00:00"),
                ),
                (
                    reason_key,
                    serde_json::json!(format!(
                        "{} (the upload timed out)",
                        bir_core::background_cron::OUTCOME_UNKNOWN
                    )),
                ),
            ],
        )
    }

    fn resolve(code: &str, period: i64, answer: &str) -> HostResult {
        resolve_unknown_send(&args(vec![
            TIN.into(),
            code.into(),
            (RESOLVE_YEAR as i64).into(),
            period.into(),
            answer.into(),
        ]))
    }

    /// The stored row: its status column and its JSON.
    fn stored_row(id: i64) -> (String, serde_json::Value) {
        with_database(|db| {
            Ok(db
                .conn_for_tests()
                .query_row(
                    "SELECT status, data_json FROM form_drafts WHERE id = ?1",
                    [id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .map(|(status, json)| (status, serde_json::from_str(&json).unwrap()))
                .unwrap())
        })
        .unwrap()
    }

    fn send_of(id: i64) -> serde_json::Value {
        with_database(|db| Ok(crate::send_state::stored_send(db, id).unwrap())).unwrap()
    }

    #[test]
    fn the_email_came_makes_each_shape_submitted_as_a_real_send() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        for (code, period, reason_key) in SHAPES {
            let id = unknown_outcome(code, period, reason_key);
            assert_eq!(send_of(id)["stage"], "needs_attention", "{code}");
            assert_eq!(
                resolve(code, period, "received").unwrap(),
                HostValue::Null,
                "{code}"
            );
            let (status, stored) = stored_row(id);
            assert_eq!(status, "Submitted", "{code}");
            assert_eq!(stored["status"], "Submitted", "{code}");
            assert!(stored["submitted_at"].is_string(), "{code}: {stored}");
            let filename = stored["submission_filename"].as_str().unwrap_or_default();
            assert!(
                filename.ends_with(".xml") && filename.contains(code),
                "{code}: {filename}"
            );
            for gone in [
                "submitted_dry_run",
                "relay_receipt",
                "submission_claim_token",
                "submission_claimed_at",
                "submission_claim_lease_until",
                "submission_put_started_at",
                "next_retry_at",
            ] {
                assert!(
                    stored.get(gone).is_none_or(serde_json::Value::is_null),
                    "{code}: {gone} in {stored}"
                );
            }
            assert!(stored[reason_key].is_null(), "{code}: {stored}");
            // Submitted with no receipt: the screens keep what they say today.
            assert!(send_of(id).is_null(), "{code}");
            // Asked again, it is no longer waiting for an answer.
            let again = resolve(code, period, "received").unwrap_err();
            assert_eq!(again.message(), NOT_WAITING_FOR_AN_ANSWER, "{code}");
        }
    }

    /// The send's ticket stays on the return, and the Buwiz account is asked for the BIR's
    /// confirmation from then on: it may be there already.
    #[test]
    fn the_email_came_keeps_the_ticket_and_looks_for_the_confirmation() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        for (code, period, reason_key) in SHAPES {
            let id = unknown_outcome(code, period, reason_key);
            with_database(|db| {
                let filename =
                    format!("{TIN}-{code}v2018-{period:02}2024#123456788@buwiz.com#.xml");
                let conn = db.conn_for_tests();
                conn.execute(
                    "UPDATE form_drafts SET data_json = json_set(data_json,
                        '$.relay_ticket_jti', 'jti-1', '$.submission_filename', ?1) WHERE id = ?2",
                    (filename, id),
                )
                .unwrap();
                conn.execute("DELETE FROM job_queue", []).unwrap();
                Ok(())
            })
            .unwrap();
            resolve(code, period, "received").unwrap();
            assert_eq!(stored_row(id).1["relay_ticket_jti"], "jti-1", "{code}");
            let looks = with_database(|db| {
                let command = bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND;
                let jobs = db.list_jobs().unwrap().into_iter();
                Ok(jobs
                    .filter(|job| job.command.as_deref() == Some(command))
                    .map(|job| job.status)
                    .collect::<Vec<_>>())
            });
            assert_eq!(looks.unwrap(), ["Queued"], "{code}");
        }
    }

    /// #527 box 20: when the pending relay send belongs to a server the device no longer signs
    /// into, the row is resolvable by hand. "Received" closes it as the filing truth the person
    /// confirmed; "not received" releases it to Draft. Both clear the pending relay record.
    #[test]
    fn a_send_waiting_for_a_server_left_can_be_cleared_by_hand() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
                server_url: "https://server-b.example".into(),
                access_token: "test-access".into(),
                refresh_token: "test-refresh".into(),
                access_expires_at_unix: 4_000_000_000,
                user_id: "user-a".into(),
                email: None,
                offline: false,
                last_refresh_unix: 0,
                practice_confirmed_at_unix: 0,
                practice: false,
            })
            .unwrap();
            let pending = r#"{"submission_id":"s1","server":"https://server-left.example"}"#;
            let with_ticket = r#"{"submission_id":"s1","server":"https://server-left.example",
                "jti":"jti-1","xml_sha256":"","opening":true,"noted_at":"2024-04-10T01:00:01Z"}"#;
            for (code, period, reason_key, answer, wanted, pending, ticket) in [
                (
                    "2551Q",
                    1,
                    "last_error",
                    "received",
                    "Submitted",
                    pending,
                    None,
                ),
                (
                    "1601C",
                    2,
                    "submission_error",
                    "not_received",
                    "Draft",
                    with_ticket,
                    None,
                ),
                (
                    "0619E",
                    3,
                    "submission_error",
                    "received",
                    "Submitted",
                    with_ticket,
                    Some("jti-1"),
                ),
            ] {
                let id = unknown_outcome(code, period, reason_key);
                with_database(|db| {
                    db.conn_for_tests()
                        .execute(
                            "UPDATE form_drafts SET data_json = json_set(data_json, '$.relay_pending', ?1) WHERE id = ?2",
                            (pending, id),
                        )
                        .unwrap();
                    Ok(())
                })
                .unwrap();
                assert_eq!(send_of(id)["stage"], "waiting", "{code}");
                assert_eq!(
                    send_of(id)["line"],
                    "Waiting for the server you left.",
                    "{code}"
                );
                assert_eq!(send_of(id)["can_resolve"], true, "{code}");
                resolve(code, period, answer).unwrap();
                let (status, stored) = stored_row(id);
                assert_eq!(status, wanted, "{code}");
                assert!(
                    stored
                        .get("relay_pending")
                        .is_none_or(serde_json::Value::is_null),
                    "{code}: relay_pending survived the manual clear: {stored}"
                );
                assert_eq!(stored["relay_ticket_jti"].as_str(), ticket, "{code}");
            }
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        // One child process keeps the account-file answer stable: the shared sign-in cache is
        // process-wide, while the parent suite writes sign-in files in parallel.
        run_in_scratch_process(
            "a_send_waiting_for_a_server_left_can_be_cleared_by_hand",
            &ScratchDir::new("server-left-clear"),
        );
    }

    /// While the worker asks Buwiz how the send went (`checking`), neither answer is taken and nothing moves.
    #[test]
    fn a_send_being_checked_with_buwiz_takes_no_answer() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        for (code, period, reason_key) in SHAPES {
            let id = unknown_outcome(code, period, reason_key);
            with_database(|db| {
                db.conn_for_tests()
                    .execute(
                        "UPDATE form_drafts SET data_json = json_set(data_json, '$.relay_pending', ?1) WHERE id = ?2",
                        (r#"{"submission_id":"s1"}"#, id),
                    )
                    .unwrap();
                Ok(())
            })
            .unwrap();
            assert_eq!(send_of(id)["stage"], "checking", "{code}");
            assert_eq!(send_of(id)["can_resolve"], false, "{code}");
            let before = stored_row(id);
            for answer in ["received", "not_received"] {
                let refused = resolve(code, period, answer).unwrap_err();
                assert_eq!(
                    refused.message(),
                    NOT_WAITING_FOR_AN_ANSWER,
                    "{code} {answer}"
                );
            }
            assert_eq!(stored_row(id), before, "{code}");
        }
    }

    #[test]
    fn it_did_not_arrive_puts_each_shape_back_to_draft() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        for (code, period, reason_key) in SHAPES {
            let id = unknown_outcome(code, period, reason_key);
            assert_eq!(
                resolve(code, period, "not_received").unwrap(),
                HostValue::Null,
                "{code}"
            );
            let (status, stored) = stored_row(id);
            assert_eq!(status, "Draft", "{code}");
            assert_eq!(stored["status"], "Draft", "{code}");
            assert!(
                stored
                    .get("submission_claim_token")
                    .is_none_or(serde_json::Value::is_null),
                "{code}"
            );
            assert!(
                stored
                    .get("submitted_at")
                    .is_none_or(serde_json::Value::is_null),
                "{code}"
            );
            assert_eq!(
                stored[reason_key],
                bir_core::db::abandoned_claim_audit(bir_core::db::ABANDONED_CLAIM_RELEASE_REASON),
                "{code}: the release keeps its audit sentence"
            );
            // A Draft the person put back is no refusal: nothing to say.
            assert!(send_of(id).is_null(), "{code}");
            let again = resolve(code, period, "not_received").unwrap_err();
            assert_eq!(again.message(), NOT_WAITING_FOR_AN_ANSWER, "{code}");
        }
    }

    #[test]
    fn an_answer_is_refused_unless_the_return_waits_for_one() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::open_room::room_test_turn();
        setup();
        for (code, period, reason_key) in SHAPES {
            // Not saved at all.
            let missing = resolve(code, period, "received").unwrap_err();
            assert!(
                missing.message().starts_with("No saved"),
                "{code}: {}",
                missing.message()
            );
            let unchanged = |id: i64, before: &(String, serde_json::Value)| {
                assert_eq!(&stored_row(id), before, "{code}: a refusal changes nothing");
            };
            for (status, set) in [
                (
                    "Draft",
                    vec![(reason_key, serde_json::json!("Refused. (tin_not_active)"))],
                ),
                ("Queued", vec![]),
                ("Queued", vec![(reason_key, serde_json::json!("Held."))]),
                (
                    "Submitted",
                    vec![(
                        "submitted_at",
                        serde_json::json!("2024-04-10T01:00:00+00:00"),
                    )],
                ),
            ] {
                let id = stored_return(code, period, status, &set);
                let before = stored_row(id);
                for answer in ["received", "not_received"] {
                    let error = resolve(code, period, answer).unwrap_err();
                    assert_eq!(
                        error.message(),
                        NOT_WAITING_FOR_AN_ANSWER,
                        "{code} {status}"
                    );
                }
                unchanged(id, &before);
                with_database(|db| {
                    db.conn_for_tests()
                        .execute("DELETE FROM form_drafts WHERE id = ?1", [id])
                        .unwrap();
                    Ok(())
                })
                .unwrap();
            }
            // This process's worker is sending it now. The set of jobs in flight is one per process, and the other
            // tests here answer for the same taxpayer and periods on their own threads: a period no other test uses,
            // so marking this one in flight can never make their returns read as being sent.
            let period = period + SHAPES.len() as i64;
            let id = unknown_outcome(code, period, reason_key);
            let before = stored_row(id);
            let (summary, _) =
                with_database(|db| Ok(db.draft_summary_and_json(id).unwrap().unwrap())).unwrap();
            let key = bir_core::background_cron::submission_job_key(
                &summary.form_code,
                &summary.tin,
                summary.taxable_year,
                summary.month,
                summary.quarter,
            );
            assert_eq!(
                key,
                format!("form:{code}:{TIN}:{RESOLVE_YEAR}:{period}"),
                "the worker's key"
            );
            // Production keys carry the room (F6); with no room open the slot's prefix is the
            // fixed key, the same one send_of reads through job_key_prefix.
            let key = bir_core::background_cron::room_job_key(
                &bir_core::background_cron::fixed_room_key(),
                &key,
            );
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .insert(key.clone());
            let sending = send_of(id);
            let refusals: Vec<_> = ["received", "not_received"]
                .into_iter()
                .map(|answer| {
                    resolve(code, period, answer)
                        .unwrap_err()
                        .message()
                        .to_string()
                })
                .collect();
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .remove(&key);
            assert_eq!(sending["stage"], "sending", "{code}");
            assert_eq!(refusals, [SENDING_NOW, SENDING_NOW], "{code}");
            unchanged(id, &before);
            // An answer that is neither.
            let odd = resolve(code, period, "maybe").unwrap_err();
            assert!(odd.message().contains("received"), "{code}");
            unchanged(id, &before);
        }
        // 2551Q and 1601C need their quarter and month.
        let error = resolve("2551Q", 5, "received").unwrap_err();
        assert!(error.message().contains("quarter"), "{}", error.message());
        let error = resolve("1601C", 13, "received").unwrap_err();
        assert!(error.message().contains("month"), "{}", error.message());
    }

    /// `submitted_dry_run` is the worker's: a save never stores a client's.
    #[test]
    fn a_save_never_stores_a_clients_dry_run_fact() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let sent = serde_json::json!({
            "created_at": "2026-02-01T00:00:00+00:00",
            "submitted_at": "2026-02-05T00:00:00+00:00",
            "submitted_dry_run": true,
            "lifecycle": { "submitted_dry_run": true },
        });
        save_form_draft(&args(vec![
            TIN.into(),
            "0619E".into(),
            2026_i64.into(),
            1_i64.into(),
            "Submitted".into(),
            json(sent),
        ]))
        .unwrap();
        let stored = with_database(|db| {
            Ok(db
                .get_form_draft::<serde_json::Value>(TIN, "0619E", 2026, Some(1))
                .unwrap()
                .unwrap())
        })
        .unwrap();
        assert_eq!(stored["submitted_at"], "2026-02-05T00:00:00+00:00");
        assert!(stored.get("submitted_dry_run").is_none(), "{stored}");
        assert!(
            stored["lifecycle"].get("submitted_dry_run").is_none(),
            "{stored}"
        );
    }

    /// Round 3, item 4: the generic save never stores a client's
    /// `trigger_date_entered`; a stored flag for the same date is kept.
    #[test]
    fn the_generic_save_keeps_only_the_stored_trigger_flag() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let save = |data: serde_json::Value| {
            save_form_draft(&args(vec![
                TIN.into(),
                "1800".into(),
                2026_i64.into(),
                1_i64.into(),
                "Draft".into(),
                json(data),
            ]))
            .unwrap()
        };
        let stored = |field: &str| {
            with_database(|db| {
                Ok(db
                    .get_form_draft::<serde_json::Value>(TIN, "1800", 2026, Some(1))
                    .unwrap()
                    .unwrap()[field]
                    .clone())
            })
            .unwrap()
        };
        let gift = serde_json::json!({
            "donation_month": 9, "donation_day": 15, "donation_year": 2026,
            "created_at": "2026-10-01T00:00:00+00:00",
            "trigger_date_entered": true,
        });
        save(gift.clone());
        assert_eq!(stored("trigger_date_entered"), serde_json::Value::Null);
        // A flag stored for this date (as the page's own save leaves it) is
        // kept on a generic save of the same date, and dropped when the
        // date changes.
        with_database(|db| {
            let mut flagged = gift.clone();
            flagged["trigger_date_entered"] = serde_json::json!(true);
            db.save_form_draft(
                TIN,
                "1800",
                2026,
                Some(1),
                &bir_core::forms::FilingStatus::Draft,
                &flagged,
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        save(gift.clone());
        assert_eq!(stored("trigger_date_entered"), true);
        // Another draft (created_at) with the same date does not inherit it.
        let mut other = gift.clone();
        other["created_at"] = serde_json::json!("2026-10-02T00:00:00+00:00");
        save(other);
        assert_eq!(stored("trigger_date_entered"), serde_json::Value::Null);
        save(gift.clone());
        assert_eq!(stored("trigger_date_entered"), serde_json::Value::Null);
        let mut moved = gift;
        moved["donation_day"] = serde_json::json!(16);
        save(moved);
        assert_eq!(stored("trigger_date_entered"), serde_json::Value::Null);
        // The marker is host state too (P5-7): a forged `true` on an
        // unmarked stored row does not persist, and a payload that omits
        // the key keeps a stored row's marker. The row is `gift` again
        // (the moved date above was the last save).
        let mut gift = serde_json::json!({
            "donation_month": 9, "donation_day": 15, "donation_year": 2026,
            "created_at": "2026-10-01T00:00:00+00:00",
            "trigger_date_entered": true,
        });
        save(gift.clone());
        let mut forged = gift.clone();
        forged["trigger_date_model"] = serde_json::json!(true);
        save(forged);
        assert_eq!(stored("trigger_date_model"), serde_json::Value::Null);
        with_database(|db| {
            let mut marked = gift.clone();
            marked["trigger_date_model"] = serde_json::json!(true);
            marked["trigger_date_entered"] = serde_json::json!(true);
            db.save_form_draft(
                TIN,
                "1800",
                2026,
                Some(1),
                &bir_core::forms::FilingStatus::Draft,
                &marked,
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        // A payload that omits the lifecycle keys keeps the stored row's.
        gift.as_object_mut().unwrap().remove("trigger_date_entered");
        save(gift);
        assert_eq!(stored("trigger_date_model"), true);
        assert_eq!(stored("trigger_date_entered"), true);
    }

    /// Round 5, item 6: on an open-ended form the generic save with no
    /// entry adds a new one, so it checks that (absent) row, not entry 1:
    /// a 1606 sale copied from a flagged entry 1 does not inherit its flag.
    #[test]
    fn the_generic_save_checks_the_row_it_writes() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let sale = serde_json::json!({
            "transaction_month": 9, "transaction_day": 18, "transaction_year": 2026,
            "created_at": "2026-10-01T00:00:00+00:00",
            "trigger_date_entered": true,
            "trigger_parts_typed": ["transaction_day", "transaction_month", "transaction_year"],
        });
        with_database(|db| {
            db.save_form_draft(
                TIN,
                "1606",
                2026,
                Some(1),
                &bir_core::forms::FilingStatus::Draft,
                &sale,
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        save_form_draft(&args(vec![
            TIN.into(),
            "1606".into(),
            2026_i64.into(),
            HostValue::Null,
            "Draft".into(),
            json(sale.clone()),
        ]))
        .unwrap();
        let rows: Vec<String> = with_database(|db| {
            let mut stmt = db
                .conn_for_tests()
                .prepare("SELECT data_json FROM form_drafts WHERE form_code = '1606' ORDER BY id")
                .unwrap();
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            Ok(rows)
        })
        .unwrap();
        assert_eq!(rows.len(), 2, "a new entry");
        assert!(
            rows[0].contains("trigger_date_entered"),
            "entry 1 as stored"
        );
        assert!(!rows[1].contains("trigger_date_entered"), "{}", rows[1]);
        assert!(!rows[1].contains("trigger_parts_typed"), "{}", rows[1]);
    }

    /// The 2551Q and 1601C arms store no trigger flag. This holds because
    /// `Form2551QDraft` and `Form1601CDraft` have no such field: the arms
    /// overlay the client's data on a fresh typed draft, and serde drops
    /// the unknown key. It fails if either draft type gains the field
    /// without its arm settling it.
    #[test]
    fn the_typed_arms_of_the_generic_save_store_no_trigger_flag() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        for (code, slot) in [("2551Q", 1_i64), ("1601C", 1)] {
            save_form_draft(&args(vec![
                TIN.into(),
                code.into(),
                2026_i64.into(),
                slot.into(),
                "Draft".into(),
                json(serde_json::json!({ "trigger_date_entered": true })),
            ]))
            .unwrap_or_else(|error| panic!("{code}: {error}"));
            let stored: String = with_database(|db| {
                Ok(db
                    .conn_for_tests()
                    .query_row(
                        "SELECT data_json FROM form_drafts WHERE form_code = ?1",
                        [code],
                        |row| row.get(0),
                    )
                    .unwrap())
            })
            .unwrap();
            assert!(!stored.contains("trigger_date_entered"), "{code}: {stored}");
        }
    }

    fn has_totp() -> bool {
        with_database(|db| Ok(taxpayer_credentials(db, ROOT)?.totp_secret.is_some())).unwrap()
    }

    fn current_code(secret: &str) -> String {
        use totp_rs::{Algorithm, Secret, TOTP};
        let bytes = Secret::Encoded(secret.to_string()).to_bytes().unwrap();
        TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, None, String::new())
            .unwrap()
            .generate_current()
            .unwrap()
    }

    const ROOT: &str = "123456788";
    const BRANCH: &str = "12345678800001";
    const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

    fn s(value: &str) -> HostValue {
        HostValue::Str(value.into())
    }

    #[test]
    fn global_hotkey_round_trip_rejects_an_unknown_key() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let info = to_json(&system_info().unwrap());
        assert!(info["global_hotkey"].is_null());
        assert!(
            info["logs_dir"].as_str().unwrap().ends_with("logs"),
            "{}",
            info["logs_dir"]
        );
        // Linux is ~/.taxman-ebir. macOS is the App Group container, Windows
        // is %LOCALAPPDATA%\Taxman\eBIRForms. The field must be that path.
        assert_eq!(
            info["data_dir"].as_str().unwrap(),
            bir_core::platform::data_dir().display().to_string()
        );
        assert!(info["hotkey_presets"].as_array().unwrap().len() >= 4);

        set_global_hotkey(&args(vec![s("control+alt+E")])).unwrap();
        assert_eq!(
            to_json(&system_info().unwrap())["global_hotkey"],
            "control+alt+E"
        );

        let refused = set_global_hotkey(&args(vec![s("control+notakey")])).unwrap_err();
        assert!(refused.message().contains("not one"));
        assert_eq!(
            to_json(&system_info().unwrap())["global_hotkey"],
            "control+alt+E",
            "a refused chord leaves the stored one"
        );

        set_global_hotkey(&args(vec![s("  ")])).unwrap();
        assert!(to_json(&system_info().unwrap())["global_hotkey"].is_null());
    }

    /// The old shell's listener registers a to z, 0 to 9 and F1 to F12: with its hooks (the default ones here) the keys only the
    /// NSH app registers are refused by `set_global_hotkey`, whatever the case, and the stored chord is left as it was.
    #[test]
    fn global_hotkey_refuses_the_keys_only_the_nsh_app_registers() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_global_hotkey(&args(vec![s("control+alt+E")])).unwrap();
        for key in crate::hotkey_combo::NSH_KEYS {
            for combo in [
                format!("control+alt+{key}"),
                format!("super+shift+{}", key.to_lowercase()),
            ] {
                let refused = set_global_hotkey(&args(vec![s(&combo)])).unwrap_err();
                assert_eq!(
                    refused.message(),
                    crate::hotkey_combo::NOT_REGISTRABLE,
                    "{combo}"
                );
            }
        }
        assert_eq!(
            to_json(&system_info().unwrap())["global_hotkey"],
            "control+alt+E",
            "a refused chord leaves the stored one"
        );
        // The old keys still register, F12 the last of them.
        set_global_hotkey(&args(vec![s("control+alt+F12")])).unwrap();
        set_global_hotkey(&args(vec![s("")])).unwrap();
    }

    #[test]
    fn log_retention_round_trip_refuses_out_of_range() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_log_retention(&args(vec![30_i64.into()])).unwrap();
        assert_eq!(to_json(&system_info().unwrap())["log_retention_days"], 30);

        let refused = set_log_retention(&args(vec![0_i64.into()])).unwrap_err();
        assert!(refused.message().contains("between"));
        assert_eq!(
            to_json(&system_info().unwrap())["log_retention_days"],
            30,
            "a refused value leaves the stored one"
        );

        let refused = set_log_retention(&args(vec![400_i64.into()])).unwrap_err();
        assert!(refused.message().contains("between"));
        assert_eq!(to_json(&system_info().unwrap())["log_retention_days"], 30);
    }

    fn add_branch() {
        with_database(|db| {
            db.create_branch(
                ROOT,
                bir_core::tax_profile::NewBranch {
                    branch_code: "00001".into(),
                    name: "Makati branch".into(),
                    fields: Default::default(),
                },
            )
            .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    fn add_second_taxpayer() {
        with_database(|db| {
            db.create_taxpayer(NewTaxpayer {
                tin_root: "987654321".into(),
                name: "Other Client Corp".into(),
                taxpayer_type: TaxpayerType::Corporation,
                birth_date: None,
                head_office: BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "2 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000001".into(),
                    email: "other@example.com".into(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    fn client_sign_in() {
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
    }

    /// The central host table refuses owner, PIN, delete, merge and Settings
    /// writes through the real exported verbs before any of their bodies run.
    #[test]
    fn client_host_verbs_refuse_owner_writes_and_allow_only_the_clients_own_tin() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_second_taxpayer();
        client_sign_in();
        let host = module();
        let refused = crate::client_scope::CLIENT_WRITE_REFUSED;
        for (name, arguments) in [
            ("set_admin_pin", args(vec![s("1111")])),
            ("create_recovery_key", args(vec![])),
            ("set_taxpayer_pin", args(vec![s("987654321"), s("1111")])),
            (
                "set_taxpayer_totp",
                args(vec![s("987654321"), HostValue::Null]),
            ),
            ("delete_taxpayer", args(vec![s("987654321")])),
            (
                "set_taxpayer_archived",
                args(vec![s("987654321"), HostValue::Bool(true)]),
            ),
            (
                "update_taxpayer",
                args(vec![s("987654321"), HostValue::Object(vec![])]),
            ),
            (
                "move_taxpayer_tin",
                args(vec![s("987654321"), s("987654322")]),
            ),
            ("grant_send", args(vec![s("98765432100000"), s("2551Q")])),
            (
                "queue_form_draft",
                args(vec![
                    s("98765432100000"),
                    s("2551Q"),
                    HostValue::Number(2026.0),
                    HostValue::Number(1.0),
                ]),
            ),
            ("set_client_handoff", args(vec![HostValue::Bool(false)])),
            ("set_setting", args(vec![s("theme_preference"), s("dark")])),
            ("set_global_hotkey", args(vec![s("control+alt+E")])),
        ] {
            let error = host.call(name, &arguments).unwrap_err();
            assert_eq!(error.message(), refused, "{name}");
        }
        let error = match host.begin("set_owner_pin", &args(vec![s("1111")])) {
            Err(error) => error,
            Ok(_) => panic!("set_owner_pin started inside a client session"),
        };
        assert_eq!(error.message(), refused, "set_owner_pin");
        host.call("set_taxpayer_pin", &args(vec![s(ROOT), s("0817")]))
            .unwrap();
        host.call("profile_detail", &args(vec![s(TIN)])).unwrap();
    }

    /// The sign-in verbs are the controlled exception to the client table: a wrong
    /// credential changes nothing, and only a verified credential replaces the persisted
    /// scope in the same host call.
    #[test]
    fn only_a_verified_client_sign_in_replaces_the_scope() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_second_taxpayer();
        set_taxpayer_pin(&args(vec![s(ROOT), s("4321")])).unwrap();
        set_taxpayer_pin(&args(vec![s("987654321"), s("1111")])).unwrap();
        let host = module();
        assert_eq!(
            host.call("sign_in_taxpayer_pin", &args(vec![s(ROOT), s("4321")]))
                .unwrap(),
            HostValue::Bool(true)
        );
        assert_eq!(
            host.call(
                "sign_in_taxpayer_pin",
                &args(vec![s("987654321"), s("0000")])
            )
            .unwrap(),
            HostValue::Bool(false)
        );
        with_database(|db| {
            assert_eq!(
                crate::client_session::client_scope(db)?.as_deref(),
                Some(ROOT),
                "a wrong PIN must not replace the scope"
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(
            host.call(
                "sign_in_taxpayer_pin",
                &args(vec![s("987654321"), s("1111")])
            )
            .unwrap(),
            HostValue::Bool(true)
        );
        with_database(|db| {
            assert_eq!(
                crate::client_session::client_scope(db)?.as_deref(),
                Some("987654321"),
                "the verified PIN replaces the scope"
            );
            Ok(())
        })
        .unwrap();
    }

    /// A real sign-in verb, not a hand-written record, puts the exported host
    /// into the client scope its next verb sees.
    #[test]
    fn a_real_client_sign_in_verb_scopes_the_next_host_write() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        setup_helpdesk(&args(vec![s("1234")])).unwrap();
        set_taxpayer_pin(&args(vec![s(ROOT), s("4321")])).unwrap();
        let host = module();
        let signed_in = host.call("sign_in_taxpayer_pin", &args(vec![s(ROOT), s("4321")]));
        assert_eq!(signed_in.unwrap(), HostValue::Bool(true));
        let error = host
            .call(
                "create_taxpayer",
                &args(vec![json(serde_json::json!({"tin_root": "000-123-453", "name": "Juana Santos", "taxpayer_type": "Individual", "head_office": {}}))]),
            )
            .unwrap_err();
        assert_eq!(error.message(), crate::client_session::ADD_PROFILE_REFUSED);
    }

    /// Reads are scoped on the host: rows naming another TIN never leave the
    /// exported verb inside the client session.
    #[test]
    fn client_host_reads_answer_only_the_clients_own_profile() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_second_taxpayer();
        client_sign_in();
        let host = module();
        for verb in ["list_taxpayers"] {
            let answer = to_json(&host.call(verb, &args(vec![])).unwrap());
            let rows = answer.as_array().unwrap();
            assert_eq!(rows.len(), 1, "{verb}: {answer}");
            assert!(
                rows[0].to_string().contains(ROOT),
                "{verb} kept the client: {answer}"
            );
            assert!(
                !rows[0].to_string().contains("987654321"),
                "{verb} leaked the other profile: {answer}"
            );
        }
    }

    /// Neither the end verb nor an owner-less transition clears the client
    /// record; a verified owner/help-desk credential does.
    #[test]
    fn client_exit_needs_verified_owner_proof() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        client_sign_in();
        let host = module();
        with_database(|db| {
            assert_eq!(
                crate::client_session::client_scope(db)?.as_deref(),
                Some(ROOT)
            );
            db.set_setting("access_mode", "helpdesk")
                .map_err(db_error)?;
            db.set_setting("app_lock_pin_hash", &bir_core::pin::hash("2468").unwrap())
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        assert!(truthy(
            host.call("verify_admin_pin", &args(vec![s("2468")]))
        ));
        with_database(|db| {
            assert_eq!(crate::client_session::client_scope(db)?, None);
            Ok(())
        })
        .unwrap();
    }

    /// A PIN written now is a salted Argon2id string immediately, never even
    /// transiently the old bare SHA-256 form.
    #[test]
    fn client_host_pin_writes_store_salted_slow_hashes_immediately() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        client_sign_in();
        let host = module();
        host.call("set_taxpayer_pin", &args(vec![s(ROOT), s("0817")]))
            .unwrap();
        let stored = with_database(|db| Ok(taxpayer_credentials(db, ROOT)?.pin_hash))
            .unwrap()
            .unwrap();
        assert!(stored.starts_with("$argon2id$"), "{stored}");
        assert_ne!(stored, bir_core::crypto::hash_pin("0817"));
    }

    /// Route-3 device filing pickup is owner-only: in a client session the exported verb is
    /// refused by the host table before any network or filing-row work can start.
    #[test]
    fn device_filing_pull_is_owner_only_in_a_client_session() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        client_sign_in();
        let error = module()
            .call("pull_device_filings", &args(vec![]))
            .unwrap_err();
        assert_eq!(error.message(), crate::client_scope::CLIENT_WRITE_REFUSED);
    }

    /// A client sees no owner setup facts: not the mode, not whether an admin PIN exists,
    /// not the recovery-key or authenticator facts, and not the owner root.
    #[test]
    fn client_auth_state_hides_every_owner_credential_fact() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_second_taxpayer();
        module().call("setup_solo", &args(vec![s(ROOT)])).unwrap();
        module()
            .call("set_taxpayer_pin", &args(vec![s(ROOT), s("0817")]))
            .unwrap();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, "987654321"))
            .unwrap();
        let answer =
            crate::bir_module::to_json(&module().call("auth_state", &args(vec![])).unwrap());
        assert_eq!(
            answer["setup_complete"], true,
            "the client still knows setup finished"
        );
        for key in [
            "mode",
            "admin_root",
            "has_admin_pin",
            "has_admin_totp",
            "has_recovery_key",
        ] {
            assert!(answer[key].is_null(), "{key} leaked owner state: {answer}");
        }
    }

    fn profile_credentials(tin: &str) -> (Option<String>, Option<String>) {
        with_database(|db| {
            let profile = get_profile_by_tin(db, tin)?;
            Ok((
                profile.profile_pin_hash.clone(),
                profile.totp_secret.clone(),
            ))
        })
        .unwrap()
    }

    fn truthy(result: HostResult) -> bool {
        let answer = result.unwrap() == HostValue::Bool(true);
        answer
    }

    fn state() -> serde_json::Value {
        to_json(&auth_state().unwrap())
    }

    fn set(key: &str, value: &str) {
        with_database(|db| db.set_setting(key, value).map_err(db_error)).unwrap();
    }

    #[test]
    fn set_taxpayer_totp_needs_a_matching_code_and_clears_with_null() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let wrong = set_taxpayer_totp(&args(vec![s(ROOT), s(SECRET), s("000000")]));
        if current_code(SECRET) != "000000" {
            assert!(wrong.unwrap_err().message().contains("does not match"));
            assert!(!has_totp());
        }
        set_taxpayer_totp(&args(vec![s(ROOT), s(SECRET), s(&current_code(SECRET))])).unwrap();
        assert!(has_totp());
        assert!(truthy(verify_taxpayer_totp(&args(vec![
            s(ROOT),
            s(&current_code(SECRET))
        ]))));
        set_taxpayer_totp(&args(vec![s(ROOT), HostValue::Null])).unwrap();
        assert!(!has_totp());
    }

    #[test]
    fn credentials_are_stored_once_per_taxpayer_not_on_branches() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        assert_eq!(profile_credentials(TIN), (None, None));
        assert_eq!(profile_credentials(BRANCH), (None, None));
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("1234")
        ]))));
        assert_eq!(
            to_json(&taxpayer_auth(&args(vec![s(ROOT)])).unwrap()),
            serde_json::json!({"has_pin": true, "has_totp": false})
        );

        // The legacy per-branch setter writes the same taxpayer PIN.
        set_profile_pin(&args(vec![s(BRANCH), s("2222")])).unwrap();
        assert_eq!(profile_credentials(BRANCH), (None, None));
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("2222")]))));

        assert!(set_taxpayer_pin(&args(vec![s(ROOT), s("12345")])).is_err());
        set_taxpayer_pin(&args(vec![s(ROOT), HostValue::Null])).unwrap();
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("2222")
        ]))));
    }

    #[test]
    fn six_wrong_pins_make_even_the_right_one_wait() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        for _ in 0..5 {
            assert!(!truthy(verify_taxpayer_pin(&args(vec![
                s(ROOT),
                s("1111")
            ]))));
        }
        let sixth = verify_taxpayer_pin(&args(vec![s(ROOT), s("1111")])).unwrap_err();
        assert!(
            sixth.to_string().contains("Too many wrong tries"),
            "{sixth}"
        );
        assert!(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).is_err());
    }

    #[test]
    fn auth_state_is_unset_until_first_launch_setup() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        assert_eq!(
            state(),
            serde_json::json!({
                "setup_complete": false,
                "mode": null,
                "admin_root": null,
                "has_admin_pin": false,
                "has_admin_totp": false,
                "has_recovery_key": false,
                "mac_login_available": mac_login_available(),
            })
        );
        assert!(!truthy(verify_admin_pin(&args(vec![s("0817")]))));
        assert!(set_admin_pin(&args(vec![s("0817")])).is_err());
        assert!(create_recovery_key().is_err());
    }

    const OTHER_ROOT: &str = "987654321";

    fn add_other_taxpayer() {
        with_database(|db| {
            db.create_taxpayer(NewTaxpayer {
                tin_root: OTHER_ROOT.into(),
                name: "Maria Santos".into(),
                taxpayer_type: TaxpayerType::Individual,
                birth_date: None,
                head_office: BranchFacts {
                    rdo_code: "043".into(),
                    registered_address: "2 Sample Road, Makati".into(),
                    zip_code: "1200".into(),
                    phone: String::new(),
                    email: String::new(),
                },
            })
            .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
    }

    fn null() -> HostValue {
        HostValue::Null
    }

    fn message(result: HostResult) -> String {
        result.unwrap_err().message().to_owned()
    }

    fn key_of(result: HostResult) -> String {
        to_json(&result.unwrap())["recovery_key"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn change_owner_moves_the_admin_to_another_taxpayer() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_other_taxpayer();
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        let old_key = key_of(create_recovery_key());

        let to_other = |pin: &str| change_owner(&args(vec![s(OTHER_ROOT), s(pin), null()]));
        assert!(message(to_other("1111")).contains("not the admin"));
        assert!(message(to_other("0817")).contains("no PIN or authenticator"));
        set_taxpayer_pin(&args(vec![s(OTHER_ROOT), s("2468")])).unwrap();
        with_database(|db| db.set_taxpayer_archived(OTHER_ROOT, true).map_err(db_error)).unwrap();
        assert!(message(to_other("0817")).contains("archived"));
        with_database(|db| {
            db.set_taxpayer_archived(OTHER_ROOT, false)
                .map_err(db_error)
        })
        .unwrap();
        assert!(change_owner(&args(vec![s("000000000"), s("0817"), null()])).is_err());
        assert!(message(change_owner(&args(vec![s(ROOT), s("0817"), null()]))).contains("already"));
        assert_eq!(state()["admin_root"], ROOT, "refusals change nothing");

        let new_key = key_of(to_other("0817"));
        assert_eq!(state()["mode"], "solo");
        assert_eq!(state()["admin_root"], OTHER_ROOT);
        assert!(truthy(verify_admin_pin(&args(vec![s("2468")]))));
        assert!(!truthy(verify_admin_pin(&args(vec![s("0817")]))));
        // The old owner keeps their own PIN and is now an ordinary taxpayer.
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(true)])).unwrap();
        assert!(set_taxpayer_archived(&args(vec![s(OTHER_ROOT), HostValue::Bool(true)])).is_err());
        // The previous admin's recovery key is dead; the new one works once.
        assert!(!truthy(use_recovery_key(&args(vec![s(&old_key)]))));
        assert!(truthy(use_recovery_key(&args(vec![s(&new_key)]))));
    }

    #[test]
    fn wrong_admin_codes_at_a_setup_change_count_toward_the_lockout() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_other_taxpayer();
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        set_taxpayer_pin(&args(vec![s(OTHER_ROOT), s("2468")])).unwrap();
        let attempt = |pin: &str| change_owner(&args(vec![s(OTHER_ROOT), s(pin), null()]));
        for _ in 0..5 {
            assert!(message(attempt("1111")).contains("not the admin"));
        }
        assert!(message(attempt("1111")).contains("Too many wrong tries"));
        // Locked: even the right PIN waits, and nothing changed.
        assert!(message(attempt("0817")).contains("Too many wrong tries"));
        assert!(
            verify_admin_pin(&args(vec![s("0817")])).is_err(),
            "admin sign-in shares the same count"
        );
        assert_eq!(state()["admin_root"], ROOT);
    }

    #[test]
    fn change_to_helpdesk_and_back_to_an_owner() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_other_taxpayer();
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        set_admin_totp(&args(vec![s(SECRET), s(&current_code(SECRET))])).unwrap();

        assert!(
            message(change_to_helpdesk(&args(vec![
                s("1111"),
                null(),
                s("4321")
            ])))
            .contains("not the admin")
        );
        assert!(change_to_helpdesk(&args(vec![s("0817"), null(), s("12")])).is_err());
        assert_eq!(state()["mode"], "solo", "refusals change nothing");

        // Confirming with the authenticator code works as well as the PIN.
        let key = key_of(change_to_helpdesk(&args(vec![
            null(),
            s(&current_code(SECRET)),
            s("4321"),
        ])));
        assert_eq!(key.len(), 19);
        assert_eq!(state()["mode"], "helpdesk");
        assert_eq!(state()["admin_root"], "000000000");
        assert_eq!(
            state()["has_admin_totp"],
            false,
            "no authenticator carried over"
        );
        assert!(truthy(verify_admin_pin(&args(vec![s("4321")]))));
        assert!(!truthy(verify_admin_pin(&args(vec![s("0817")]))));
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        assert!(
            truthy(verify_admin_pin(&args(vec![s("4321")]))),
            "back in as admin"
        );
        // The former owner is no longer protected from archiving.
        set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(true)])).unwrap();
        set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(false)])).unwrap();
        assert!(
            message(change_to_helpdesk(&args(vec![
                s("4321"),
                null(),
                s("5555")
            ])))
            .contains("already")
        );

        // Back to solo with another taxpayer as the owner.
        set_taxpayer_pin(&args(vec![s(OTHER_ROOT), s("2468")])).unwrap();
        assert!(
            change_owner(&args(vec![s(OTHER_ROOT), s("0817"), null()])).is_err(),
            "help desk PIN needed"
        );
        change_owner(&args(vec![s(OTHER_ROOT), s("4321"), null()])).unwrap();
        assert_eq!(state()["mode"], "solo");
        assert_eq!(state()["admin_root"], OTHER_ROOT);
        assert!(truthy(verify_admin_pin(&args(vec![s("2468")]))));
        let leftover = with_database(|db| Ok(setting(db, ADMIN_PIN_HASH)?.is_some())).unwrap();
        assert!(!leftover, "the help desk admin PIN is removed");
    }

    #[test]
    fn solo_admin_is_the_owner_taxpayer() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        assert!(setup_solo(&args(vec![s("000000000")])).is_err());
        assert!(
            setup_solo(&args(vec![s("999999999")])).is_err(),
            "no such taxpayer"
        );
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        assert!(setup_solo(&args(vec![s(ROOT)])).is_err(), "only once");
        assert!(setup_helpdesk(&args(vec![s("1111")])).is_err(), "only once");
        assert_eq!(state()["mode"], "solo");
        assert_eq!(state()["admin_root"], ROOT);

        // One code: the owner's taxpayer PIN is the admin PIN.
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        assert_eq!(state()["has_admin_pin"], true);
        assert!(truthy(verify_admin_pin(&args(vec![s("0817")]))));
        set_admin_pin(&args(vec![s("4321")])).unwrap();
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("4321")]))));
        assert!(
            truthy(verify_admin_pin(&args(vec![s("4321")]))),
            "back in as admin"
        );
        set_admin_totp(&args(vec![s(SECRET), s(&current_code(SECRET))])).unwrap();
        assert!(has_totp());
        assert!(truthy(verify_admin_totp(&args(vec![s(&current_code(
            SECRET
        ))]))));
        // The help desk settings play no part in solo mode.
        set(ADMIN_PIN_HASH, &bir_core::crypto::hash_pin("9999"));
        assert!(!truthy(verify_admin_pin(&args(vec![s("9999")]))));

        // Clearing the owner's PIN and authenticator is allowed in solo.
        set_admin_pin(&args(vec![HostValue::Null])).unwrap();
        set_admin_totp(&args(vec![HostValue::Null])).unwrap();
        assert_eq!(state()["has_admin_pin"], false);
        assert_eq!(state()["has_admin_totp"], false);
    }

    #[test]
    fn helpdesk_admin_uses_the_settings_and_keeps_one_way_in() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        assert!(setup_helpdesk(&args(vec![s("12")])).is_err());
        let created = to_json(&setup_helpdesk(&args(vec![s("0817")])).unwrap());
        assert_eq!(created["recovery_key"].as_str().unwrap().len(), 19);
        let st = state();
        assert_eq!(st["mode"], "helpdesk");
        assert_eq!(st["admin_root"], "000000000");
        assert_eq!(st["has_admin_pin"], true);
        assert_eq!(st["has_admin_totp"], false);
        assert_eq!(st["has_recovery_key"], true);
        assert!(truthy(verify_admin_pin(&args(vec![s("0817")]))));
        assert!(!truthy(verify_admin_pin(&args(vec![s("1234")]))));

        // A taxpayer's PIN is not the admin PIN in help desk mode.
        set_taxpayer_pin(&args(vec![s(ROOT), s("5555")])).unwrap();
        assert!(!truthy(verify_admin_pin(&args(vec![s("5555")]))));

        // The only way in cannot be removed.
        let refused = set_admin_pin(&args(vec![HostValue::Null])).unwrap_err();
        assert!(refused.message().contains("at least one way"));
        assert_eq!(state()["has_admin_pin"], true);

        set_admin_totp(&args(vec![s(SECRET), s(&current_code(SECRET))])).unwrap();
        assert!(truthy(verify_admin_totp(&args(vec![s(&current_code(
            SECRET
        ))]))));
        set_admin_pin(&args(vec![HostValue::Null])).unwrap();
        assert_eq!(state()["has_admin_pin"], false);
        let refused = set_admin_totp(&args(vec![HostValue::Null])).unwrap_err();
        assert!(refused.message().contains("at least one way"));
        assert_eq!(state()["has_admin_totp"], true);
    }

    #[test]
    fn a_recovery_key_works_once_and_a_new_one_replaces_it() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let first = to_json(&setup_helpdesk(&args(vec![s("0817")])).unwrap())["recovery_key"]
            .as_str()
            .unwrap()
            .to_string();
        let second = to_json(&create_recovery_key().unwrap())["recovery_key"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            !truthy(use_recovery_key(&args(vec![s(&first)]))),
            "replaced"
        );
        let typed = second.to_lowercase().replace('-', " ");
        assert!(truthy(use_recovery_key(&args(vec![s(&typed)]))));
        assert_eq!(state()["has_recovery_key"], false);
        assert!(
            !truthy(use_recovery_key(&args(vec![s(&second)]))),
            "single use"
        );
    }

    #[test]
    fn the_admin_taxpayer_cannot_be_archived_or_deleted() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        for result in [
            set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(true)])),
            delete_taxpayer(&args(vec![s(ROOT)])),
            delete_taxpayer(&args(vec![s("000000000")])),
        ] {
            assert!(result.unwrap_err().message().contains("admin account"));
        }
        // One branch may go, but not the last one.
        delete_profile(&args(vec![s(BRANCH)])).unwrap();
        assert!(delete_profile(&args(vec![s(TIN)])).is_err());
        assert!(set_profile_archived(&args(vec![s(TIN), HostValue::Bool(true)])).is_err());
        with_database(|db| {
            assert!(db.get_taxpayer(ROOT).map_err(db_error)?.is_some());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn other_taxpayers_archive_and_delete_across_every_branch() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(true)])).unwrap();
        assert!(profile_detail_archived(TIN) && profile_detail_archived(BRANCH));
        with_database(|db| {
            assert!(
                db.get_taxpayer(ROOT)
                    .map_err(db_error)?
                    .unwrap()
                    .taxpayer
                    .archived
            );
            Ok(())
        })
        .unwrap();
        set_taxpayer_archived(&args(vec![s(ROOT), HostValue::Bool(false)])).unwrap();
        assert!(!profile_detail_archived(TIN));
        delete_taxpayer(&args(vec![s(ROOT)])).unwrap();
        with_database(|db| {
            assert!(db.get_taxpayer(ROOT).map_err(db_error)?.is_none());
            assert!(db.get_profile_by_tin(BRANCH).map_err(db_error)?.is_none());
            Ok(())
        })
        .unwrap();
    }

    fn profile_detail_archived(tin: &str) -> bool {
        with_database(|db| Ok(get_profile_by_tin(db, tin)?.is_archived)).unwrap()
    }

    // ---------- the profile's credentials stay host-side ----------

    /// Distinctive values the host stores before each credential test, in
    /// `PROFILE_CREDENTIAL_KEYS` order, so a leak or an overwrite cannot
    /// pass unnoticed.
    const STORED_CREDENTIALS: [&str; 8] = [
        "stored-totp-K7Q2",
        "stored-pass-W9X4",
        "stored-access-M3R8",
        "stored-refresh-T5V1",
        "stored-pin-hash-H6N3",
        "stored-credential-id-C1D2",
        "stored-verified-key-V1E2",
        "stored-verified-at-R1F2",
    ];

    /// What a page might forge, in the same order.
    const FORGED_CREDENTIALS: [&str; 8] = [
        "forged-totp",
        "forged-pass",
        "forged-access",
        "forged-refresh",
        "forged-pin-hash",
        "forged-credential-id",
        "forged-verified-key",
        "forged-verified-at",
    ];

    fn store_credentials(tin: &str) {
        with_database(|db| {
            let mut profile = get_profile_by_tin(db, tin)?;
            let [
                totp,
                password,
                access,
                refresh,
                pin_hash,
                credential_id,
                verified_key,
                verified_at,
            ] = STORED_CREDENTIALS.map(|value| Some(value.to_string()));
            profile.email_auth_method = bir_core::profile::EmailAuthMethod::AppPassword;
            profile.imap_app_password = password.clone();
            db.save_profile(profile).map_err(db_error)?;
            let mut profile = get_profile_by_tin(db, tin)?;
            profile.totp_secret = totp;
            profile.imap_app_password = password;
            profile.oauth_access_token = access;
            profile.oauth_refresh_token = refresh;
            profile.profile_pin_hash = pin_hash;
            profile.imap_app_password_credential_id = credential_id;
            profile.imap_app_password_verified_key = verified_key;
            profile.imap_app_password_verified_at = verified_at;
            db.save_profile(profile).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
    }

    /// `tin`'s host-only credential fields, in `PROFILE_CREDENTIAL_KEYS` order.
    fn stored_credentials(tin: &str) -> [Option<String>; 8] {
        with_database(|db| {
            let mut profile = get_profile_by_tin(db, tin)?;
            Ok([
                profile.totp_secret.take(),
                profile.imap_app_password.take(),
                profile.oauth_access_token.take(),
                profile.oauth_refresh_token.take(),
                profile.profile_pin_hash.take(),
                profile.imap_app_password_credential_id.take(),
                profile.imap_app_password_verified_key.take(),
                profile.imap_app_password_verified_at.take(),
            ])
        })
        .unwrap()
    }

    /// Every credential stored on `tin` is still the one `store_credentials`
    /// wrote. A failure names the key, never a value.
    fn assert_credentials_kept(tin: &str, after: &str) {
        let stored = stored_credentials(tin);
        for ((key, value), expected) in PROFILE_CREDENTIAL_KEYS
            .into_iter()
            .zip(stored)
            .zip(STORED_CREDENTIALS)
        {
            assert!(
                value.as_deref() == Some(expected),
                "{after} changed the stored {key}"
            );
        }
    }

    /// `verb`'s profile answer carries neither a credential key nor any of
    /// `values` (in `PROFILE_CREDENTIAL_KEYS` order). A failure names the
    /// key, never a value.
    fn assert_no_credentials<const N: usize>(answer: &HostValue, verb: &str, values: [&str; N]) {
        let record = to_json(answer);
        let fields = record
            .as_object()
            .unwrap_or_else(|| panic!("{verb} answers a profile record"));
        let raw = record.to_string();
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(values) {
            assert!(!fields.contains_key(key), "{verb} sent the {key} key");
            assert!(!raw.contains(value), "{verb} sent the {key} value");
        }
    }

    /// The page reads a profile without its credentials: no key, no value,
    /// and the rest of the record is there.
    #[test]
    fn profile_detail_sends_no_credential() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        store_credentials(TIN);
        let detail = profile_detail(&args(vec![s(TIN)])).unwrap();
        assert_no_credentials(&detail, "profile_detail", STORED_CREDENTIALS);
        assert_eq!(to_json(&detail)["full_name"], "Example Trading Corp");
    }

    /// The page's round trip of `profile_detail` (a payload without the
    /// credential keys) saves its own edit and keeps all five stored values.
    #[test]
    fn save_profile_without_the_credential_keys_keeps_the_stored_ones() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        store_credentials(TIN);
        let mut page = to_json(&profile_detail(&args(vec![s(TIN)])).unwrap());
        for key in PROFILE_CREDENTIAL_KEYS {
            assert!(page.get(key).is_none(), "the payload carries no {key}");
        }
        page["phone"] = serde_json::json!("0281112222");
        let saved = save_profile(&args(vec![json(page)])).unwrap();
        assert_no_credentials(&saved, "save_profile", STORED_CREDENTIALS);
        assert_credentials_kept(TIN, "a save without the credential keys");
        let phone = with_database(|db| Ok(get_profile_by_tin(db, TIN)?.phone.clone())).unwrap();
        assert_eq!(phone, "0281112222", "the rest of the payload is saved");
    }

    /// Forged values leave the stored ones as they were, and so do forged
    /// nulls: the page can neither set nor clear a credential.
    #[test]
    fn save_profile_ignores_forged_credentials() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        store_credentials(TIN);
        let page = to_json(&profile_detail(&args(vec![s(TIN)])).unwrap());
        let (mut forged, mut nulled) = (page.clone(), page);
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(FORGED_CREDENTIALS) {
            forged[key] = serde_json::json!(value);
            nulled[key] = serde_json::Value::Null;
        }
        let saved = save_profile(&args(vec![json(forged)])).unwrap();
        assert_no_credentials(&saved, "save_profile", FORGED_CREDENTIALS);
        assert_no_credentials(&saved, "save_profile", STORED_CREDENTIALS);
        assert_credentials_kept(TIN, "a save with forged credentials");
        save_profile(&args(vec![json(nulled)])).unwrap();
        assert_credentials_kept(TIN, "a save with null credentials");
    }

    fn new_profile_payload() -> serde_json::Value {
        serde_json::json!({
            "id": null,
            "full_name": "Sample Holdings Inc",
            "tin": {"segment1": "987", "segment2": "654", "segment3": "320", "branch": "00000"},
            "rdo_code": "043",
            "line_of_business": "Holding company",
            "registered_address": "2 Sample Road, Makati",
            "zip_code": "1200",
            "phone": "0280000001",
            "email": "books@example.com",
            "default_form_type": "1702Q",
            "taxpayer_type": "Corporation",
        })
    }

    #[test]
    fn a_successful_client_sign_in_is_the_host_creation_guard() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        setup_helpdesk(&args(vec![s("1234")])).unwrap();
        set_taxpayer_pin(&args(vec![s(ROOT), s("4321")])).unwrap();
        assert!(truthy(sign_in_taxpayer_pin(&args(vec![
            s(ROOT),
            s("4321")
        ]))));

        let error = save_profile(&args(vec![json(new_profile_payload())])).unwrap_err();
        assert_eq!(error.message(), crate::client_session::ADD_PROFILE_REFUSED);
    }

    #[test]
    fn an_admin_override_is_the_host_creation_guard() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        setup_helpdesk(&args(vec![s("1234")])).unwrap();
        assert!(!truthy(open_taxpayer_with_admin_pin(&args(vec![
            s(ROOT),
            s("9999")
        ]))));
        with_database(|db| Ok(assert!(!crate::client_session::client_session_active(db)))).unwrap();
        assert!(truthy(open_taxpayer_with_admin_pin(&args(vec![
            s(ROOT),
            s("1234")
        ]))));
        with_database(|db| Ok(assert!(crate::client_session::client_session_active(db)))).unwrap();
    }

    #[test]
    fn save_profile_refuses_to_create_in_a_client_session() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
        let error = save_profile(&args(vec![json(new_profile_payload())])).unwrap_err();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(error.message(), crate::client_session::ADD_PROFILE_REFUSED);
        let profile_exists = with_database(|db| {
            Ok(db
                .get_profile("98765432000000")
                .map_err(db_error)?
                .is_some())
        })
        .unwrap();
        assert!(!profile_exists, "a refused save added the profile");
        let taxpayer_exists =
            with_database(|db| Ok(db.get_taxpayer("987654320").map_err(db_error)?.is_some()))
                .unwrap();
        assert!(!taxpayer_exists, "a refused save added the taxpayer");
    }

    /// A save for a TIN with no stored row stores no credential, whatever
    /// the payload carries.
    #[test]
    fn save_profile_for_a_new_tin_stores_no_credential() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let mut page = new_profile_payload();
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(FORGED_CREDENTIALS) {
            page[key] = serde_json::json!(value);
        }
        let saved = save_profile(&args(vec![json(page)])).unwrap();
        assert_no_credentials(&saved, "save_profile", FORGED_CREDENTIALS);
        let stored = stored_credentials("98765432000000");
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(stored) {
            assert!(value.is_none(), "a new profile stored a {key}");
        }
    }

    /// A round trip that moves the profile to a new TIN writes the same row
    /// (re-keyed by its `id`), so that row's credentials are the ones kept;
    /// the new TIN has no row of its own to take them from.
    #[test]
    fn save_profile_that_moves_the_tin_keeps_the_rows_credentials() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        store_credentials(BRANCH);
        let mut page = to_json(&profile_detail(&args(vec![s(BRANCH)])).unwrap());
        page["tin"]["branch"] = serde_json::json!("00002");
        let saved = save_profile(&args(vec![json(page)])).unwrap();
        assert_no_credentials(&saved, "save_profile", STORED_CREDENTIALS);
        assert_credentials_kept("12345678800002", "a save that moves the TIN");
        let moved =
            with_database(|db| Ok(db.get_profile_by_tin(BRANCH).map_err(db_error)?.is_none()))
                .unwrap();
        assert!(moved, "the row moved off its old TIN");
    }

    /// The third verb that answers a profile: archiving keeps the
    /// credentials stored and leaves them out of the answer.
    #[test]
    fn set_profile_archived_answers_without_credentials() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        store_credentials(TIN);
        let archived = set_profile_archived(&args(vec![s(TIN), HostValue::Bool(true)])).unwrap();
        assert_no_credentials(&archived, "set_profile_archived", STORED_CREDENTIALS);
        assert_eq!(to_json(&archived)["is_archived"], true);
        assert_credentials_kept(TIN, "archiving");
    }

    /// The authenticator's own writers still work: `set_taxpayer_totp` keeps
    /// the secret on the taxpayer, a page round trip of every branch profile
    /// neither shows it nor removes it, and the legacy per-branch
    /// `set_profile_totp` still clears and sets it.
    #[test]
    fn the_authenticator_writers_survive_a_profile_round_trip() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        set_taxpayer_totp(&args(vec![s(ROOT), s(SECRET), s(&current_code(SECRET))])).unwrap();
        for tin in [TIN, BRANCH] {
            let page = profile_detail(&args(vec![s(tin)])).unwrap();
            assert!(
                !to_json(&page).to_string().contains(SECRET),
                "profile_detail sent the authenticator secret"
            );
            save_profile(&args(vec![page])).unwrap();
        }
        assert!(has_totp(), "the round trip kept the authenticator");
        assert!(truthy(verify_taxpayer_totp(&args(vec![
            s(ROOT),
            s(&current_code(SECRET))
        ]))));
        set_profile_totp(&args(vec![s(BRANCH), HostValue::Null])).unwrap();
        assert!(!has_totp());
        set_profile_totp(&args(vec![s(BRANCH), s(SECRET), s(&current_code(SECRET))])).unwrap();
        assert!(has_totp());
    }

    /// A page cannot plant a PIN. For a taxpayer without one, a PIN hash
    /// sent through `save_profile` is neither answered nor stored: the
    /// profile row's `profile_pin_hash` stays JSON null. The next launch
    /// moves only a text value onto the taxpayer (bir-core's
    /// `test_v22_moves_credentials_onto_the_taxpayer_and_clears_branch_copies`),
    /// so the taxpayer stays without a PIN.
    #[test]
    fn a_pin_hash_from_the_page_is_not_stored() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let planted = bir_core::crypto::hash_pin("1234");
        let mut page = to_json(&profile_detail(&args(vec![s(TIN)])).unwrap());
        page["profile_pin_hash"] = serde_json::json!(planted);
        let saved = to_json(&save_profile(&args(vec![json(page)])).unwrap());
        assert!(
            saved.get("profile_pin_hash").is_none(),
            "save_profile sent the profile_pin_hash key"
        );
        assert!(
            !saved.to_string().contains(&planted),
            "save_profile sent the PIN hash"
        );
        let stored: Option<String> = with_database(|db| {
            Ok(db
                .conn_for_tests()
                .query_row(
                    "SELECT json_type(data_json, '$.profile_pin_hash') FROM profiles
                     WHERE tin = ?1",
                    [TIN],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
        assert_eq!(stored.as_deref(), Some("null"), "the row's PIN hash type");
        assert_eq!(
            to_json(&taxpayer_auth(&args(vec![s(ROOT)])).unwrap()),
            serde_json::json!({"has_pin": false, "has_totp": false})
        );
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("1234")
        ]))));
    }

    /// A PIN hash a profile row already holds (as an older build or the
    /// legacy profile editor leaves it until the next launch moves it onto
    /// the taxpayer) is in neither verb's answer, and a page round trip
    /// leaves it on the row.
    #[test]
    fn a_stored_pin_hash_survives_a_page_round_trip_unseen() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let stored = bir_core::crypto::hash_pin("0817");
        with_database(|db| {
            let mut profile = get_profile_by_tin(db, TIN)?;
            profile.profile_pin_hash = Some(stored.clone());
            db.save_profile(profile).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        let detail = profile_detail(&args(vec![s(TIN)])).unwrap();
        let saved = save_profile(&args(vec![detail.clone()])).unwrap();
        for (verb, answer) in [("profile_detail", detail), ("save_profile", saved)] {
            let record = to_json(&answer);
            assert!(
                record.get("profile_pin_hash").is_none(),
                "{verb} sent the profile_pin_hash key"
            );
            assert!(
                !record.to_string().contains(&stored),
                "{verb} sent the PIN hash"
            );
        }
        let kept = with_database(|db| {
            let mut profile = get_profile_by_tin(db, TIN)?;
            Ok(profile.profile_pin_hash.take())
        })
        .unwrap();
        assert!(
            kept.as_deref() == Some(stored.as_str()),
            "the round trip changed the stored PIN hash"
        );
    }

    /// The PIN's own writers still work around a page round trip. Each one
    /// stores the PIN on the taxpayer (the help desk admin's in settings); a
    /// round trip of every branch profile shows no hash of it, and the PIN
    /// still verifies afterwards while the one it replaced does not. The
    /// writers: `set_taxpayer_pin`, the legacy per-branch `set_profile_pin`,
    /// `set_admin_pin` for the solo owner and for the help desk, and
    /// `change_to_helpdesk`'s new admin PIN.
    #[test]
    fn the_pin_writers_survive_a_profile_round_trip() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        let round_trip = |pin: &str| {
            let hash = bir_core::crypto::hash_pin(pin);
            for tin in [TIN, BRANCH] {
                let page = profile_detail(&args(vec![s(tin)])).unwrap();
                assert!(
                    !to_json(&page).to_string().contains(&hash),
                    "profile_detail sent the PIN hash"
                );
                save_profile(&args(vec![page])).unwrap();
            }
        };
        let taxpayer_pin = |pin: &str| {
            let matched = truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s(pin)])));
            matched
        };
        let admin_pin = |pin: &str| truthy(verify_admin_pin(&args(vec![s(pin)])));

        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        round_trip("0817");
        assert!(taxpayer_pin("0817"), "set_taxpayer_pin's PIN");

        set_profile_pin(&args(vec![s(BRANCH), s("2468")])).unwrap();
        round_trip("2468");
        assert!(taxpayer_pin("2468"), "set_profile_pin's PIN");
        assert!(!taxpayer_pin("0817"), "the PIN set_profile_pin replaced");

        setup_solo(&args(vec![s(ROOT)])).unwrap();
        assert!(admin_pin("2468"), "back in as the solo admin");
        set_admin_pin(&args(vec![s("4321")])).unwrap();
        round_trip("4321");
        assert!(admin_pin("4321"), "set_admin_pin's solo PIN");
        assert!(taxpayer_pin("4321"), "the solo admin PIN is the owner's");
        assert!(!taxpayer_pin("2468"), "the PIN set_admin_pin replaced");
        assert!(admin_pin("4321"), "back in as admin");

        change_to_helpdesk(&args(vec![s("4321"), null(), s("5555")])).unwrap();
        round_trip("5555");
        assert!(admin_pin("5555"), "change_to_helpdesk's admin PIN");
        assert!(
            !admin_pin("4321"),
            "the admin PIN change_to_helpdesk replaced"
        );
        assert!(taxpayer_pin("4321"), "the former owner keeps their PIN");
        assert!(admin_pin("5555"), "back in as admin");

        set_admin_pin(&args(vec![s("6666")])).unwrap();
        round_trip("6666");
        assert!(admin_pin("6666"), "set_admin_pin's help desk PIN");
        assert!(!admin_pin("5555"), "the admin PIN set_admin_pin replaced");
    }

    /// PLAN §B.1, client PINs: a match against an old SHA-256 value rehashes it to an Argon2id PHC string in
    /// `taxpayers.pin_hash`, on a thread of its own, and clears the branch copy; both stores. The rehashed PIN
    /// still opens, a wrong one does not, and a PIN changed before the rehash lands is never overwritten.
    #[test]
    fn client_sha_pin_rehashes_on_first_match() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        add_branch();
        let stored_pin = || {
            with_database(|db| Ok(taxpayer_credentials(db, ROOT)?.pin_hash))
                .unwrap()
                .unwrap_or_default()
        };
        let branch_copies = || -> i64 {
            with_database(|db| {
                Ok(db
                    .conn_for_tests()
                    .query_row(
                        "SELECT count(*) FROM profiles
                         WHERE substr(tin, 1, 9) = ?1 AND json_type(data_json, '$.profile_pin_hash') = 'text'",
                        [ROOT],
                        |row| row.get(0),
                    )
                    .unwrap())
            })
            .unwrap()
        };

        // taxpayers.pin_hash, as an earlier version stored it.
        let old = bir_core::crypto::hash_pin("0817");
        with_database(|db| db.set_taxpayer_pin_hash(ROOT, Some(&old)).map_err(db_error)).unwrap();
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("1111")
        ]))));
        join_last_rehash();
        assert_eq!(stored_pin(), old, "a miss rehashes nothing");
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        join_last_rehash();
        let phc = stored_pin();
        assert!(phc.starts_with("$argon2id$"), "{phc}");
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("1111")
        ]))));
        join_last_rehash();
        assert_eq!(stored_pin(), phc, "an Argon2id match is not rehashed again");

        // The branch copy: the taxpayer has no PIN and a branch row still holds the old value (until the next
        // open's v22 repair lifts it). Its first match moves a PHC string onto the taxpayer and clears the copy.
        let legacy = bir_core::crypto::hash_pin("6810");
        with_database(|db| {
            db.set_taxpayer_pin_hash(ROOT, None).map_err(db_error)?;
            let mut profile = get_profile_by_tin(db, BRANCH)?;
            profile.profile_pin_hash = Some(legacy.clone());
            db.save_profile(profile).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        assert_eq!(branch_copies(), 1);
        let hash =
            with_database(|db| bir_core::export::client_pin_hash(db, BRANCH).map_err(db_error))
                .unwrap();
        assert_eq!(hash.as_deref(), Some(legacy.as_str()));
        let (matched, rehash) = client_pin_check(ROOT, hash.as_deref(), "6810");
        assert!(matched);
        start_rehash_after(matched, rehash);
        join_last_rehash();
        let lifted = stored_pin();
        assert!(lifted.starts_with("$argon2id$"), "{lifted}");
        assert_eq!(branch_copies(), 0, "the branch copy is cleared");
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("6810")]))));

        // A PIN changed between the match and the rehash is never overwritten.
        set_taxpayer_pin(&args(vec![s(ROOT), s("2468")])).unwrap();
        join_last_rehash();
        let changed = stored_pin();
        let written = with_database(|db| {
            db.upgrade_client_pin_hash(ROOT, &legacy, &bir_core::pin::hash("6810").unwrap())
                .map_err(db_error)
        })
        .unwrap();
        assert!(!written);
        assert_eq!(stored_pin(), changed);
    }

    /// A client or help-desk admin PIN written now is Argon2id immediately; one an earlier
    /// version stored in the old SHA-256 form still opens and is upgraded on its first match.
    #[test]
    fn pins_written_from_b1_on_become_argon2id() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let stored_pin = || {
            with_database(|db| Ok(taxpayer_credentials(db, ROOT)?.pin_hash))
                .unwrap()
                .unwrap_or_default()
        };
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        assert!(
            stored_pin().starts_with("$argon2id$"),
            "a new PIN is never written in the old unsalted form, even before the old rehash pass"
        );
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));

        setup_helpdesk(&args(vec![s("2468")])).unwrap();
        let admin = stored_setting(ADMIN_PIN_HASH).unwrap_or_default();
        assert!(admin.starts_with("$argon2id$"), "setup_helpdesk");
        assert!(truthy(verify_admin_pin(&args(vec![s("2468")]))));

        set_admin_pin(&args(vec![s("1357")])).unwrap();
        assert!(
            stored_setting(ADMIN_PIN_HASH)
                .unwrap_or_default()
                .starts_with("$argon2id$"),
            "set_admin_pin"
        );
        assert!(truthy(verify_admin_pin(&args(vec![s("1357")]))));
        assert!(!truthy(verify_admin_pin(&args(vec![s("2468")]))));

        // A help-desk admin PIN an earlier version stored is rehashed on its first match.
        let old = bir_core::crypto::hash_pin("1357");
        with_database(|db| db.set_setting(ADMIN_PIN_HASH, &old).map_err(db_error)).unwrap();
        assert!(truthy(verify_admin_pin(&args(vec![s("1357")]))));
        join_last_rehash();
        assert!(
            stored_setting(ADMIN_PIN_HASH)
                .unwrap_or_default()
                .starts_with("$argon2id$"),
            "on its match"
        );
    }

    /// A client's count is kept in the device store (PLAN §B.2), keyed by the room and the TIN root, and a
    /// wrong authenticator code shares the PIN's count.
    #[test]
    fn a_clients_count_is_kept_in_the_device_store() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        let count = || {
            bir_core::rooms::device_store_here()
                .with(false, |store| {
                    store.attempts(&bir_core::owner_lock::AttemptKey::client(None, ROOT))
                })
                .unwrap()
                .unwrap()
                .failures
        };
        assert!(!truthy(verify_taxpayer_pin(&args(vec![
            s(ROOT),
            s("1111")
        ]))));
        assert!(!truthy(verify_taxpayer_totp(&args(vec![
            s(ROOT),
            s("000000")
        ]))));
        assert_eq!(count(), 2);
        assert!(truthy(verify_taxpayer_pin(&args(vec![s(ROOT), s("0817")]))));
        assert_eq!(count(), 0);
        join_last_rehash();
    }

    // ---------- the page reaches only its own settings ----------

    /// The host's own read of `key`.
    fn stored_setting(key: &str) -> Option<String> {
        with_database(|db| setting(db, key)).unwrap()
    }

    /// `verb`'s answer for `key` is the page refusal, whose exact wording
    /// names the key and nothing stored under it. A failure prints neither
    /// the answer nor the refusal, since either could carry a stored value.
    fn assert_refused(answer: HostResult, verb: &str, key: &str) {
        match answer {
            Ok(_) => panic!("{verb} answered the page for `{key}`"),
            Err(refusal) => assert!(
                refusal.message() == format!("setting `{key}` is not available to the page"),
                "{verb} refused `{key}` in other words"
            ),
        }
    }

    /// (a) The page's one setting round-trips through the three verbs, and
    /// each step reaches the device store (accounts-and-lock A1: the theme
    /// is device-wide).
    #[test]
    fn the_theme_preference_round_trips_through_the_page_verbs() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let key = || s("theme_preference");
        assert_eq!(get_setting(&args(vec![key()])).unwrap(), HostValue::Null);
        assert_eq!(
            set_setting(&args(vec![key(), s("Dark")])).unwrap(),
            HostValue::Null
        );
        assert_eq!(
            bir_core::rooms::device_setting("theme_preference").as_deref(),
            Some("Dark")
        );
        assert_eq!(stored_setting("theme_preference"), None, "not the room's");
        assert_eq!(get_setting(&args(vec![key()])).unwrap(), s("Dark"));
        assert_eq!(delete_setting(&args(vec![key()])).unwrap(), HostValue::Null);
        assert_eq!(bir_core::rooms::device_setting("theme_preference"), None);
        assert_eq!(get_setting(&args(vec![key()])).unwrap(), HostValue::Null);
    }

    /// What these tests prune, open or write when they name no folder (`set_log_retention`'s log pruning, the
    /// device store `system_info` reads, the device files) is in the temp folder, never the real data folder.
    #[test]
    fn host_tests_keep_out_of_the_real_data_folder() {
        if crate::test_isolation::isolate() {
            return;
        }
        bir_core::test_env::with_vars(
            [("BIR_LOG_DIR", None::<&str>), ("BIR_DATABASE_PATH", None)],
            || {
                db::set_database_path_override(None);
                let temp = std::env::temp_dir().canonicalize().unwrap();
                let logs = bir_core::log_files::log_dir();
                std::fs::create_dir_all(&logs).unwrap();
                for dir in [
                    logs,
                    bir_core::platform::data_dir(),
                    bir_core::platform::device_dir(),
                ] {
                    assert!(
                        dir.canonicalize().unwrap().starts_with(&temp),
                        "{} is outside the temp folder",
                        dir.display()
                    );
                }
            },
        );
    }

    /// Accounts-and-lock A1 (O1): the device-wide settings a person set
    /// before A1 live in the open database. Each reader answers them until
    /// `device_settings` has a value; every write goes to `device_settings`.
    #[test]
    fn device_settings_fall_back_to_the_open_database() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        with_database(|db| {
            for (key, value) in [
                ("theme_preference", "Dark"),
                ("global_hotkey_key", "control+alt+B"),
                ("log_retention_days", "30"),
                (crate::hooks::AUTO_DOWNLOAD_SETTING, "0"),
            ] {
                db.set_setting(key, value).map_err(db_error)?;
            }
            Ok(())
        })
        .unwrap();
        let theme = || get_setting(&args(vec![s("theme_preference")])).unwrap();
        assert_eq!(theme(), s("Dark"));
        let info = to_json(&system_info().unwrap());
        assert_eq!(info["global_hotkey"], "control+alt+B");
        assert_eq!(info["log_retention_days"], 30);
        #[cfg(not(feature = "mas_build"))]
        assert_eq!(stored_global_hotkey().as_deref(), Some("control+alt+B"));
        assert_eq!(
            device_setting(crate::hooks::AUTO_DOWNLOAD_SETTING).as_deref(),
            Some("0"),
            "auto-download off in the legacy file reads off"
        );

        set_setting(&args(vec![s("theme_preference"), s("Light")])).unwrap();
        set_global_hotkey(&args(vec![s("control+alt+E")])).unwrap();
        set_log_retention(&args(vec![14_i64.into()])).unwrap();
        set_auto_update_download(&args(vec![HostValue::Bool(true)])).unwrap();
        assert_eq!(theme(), s("Light"));
        let info = to_json(&system_info().unwrap());
        assert_eq!(info["global_hotkey"], "control+alt+E");
        assert_eq!(info["log_retention_days"], 14);
        assert_eq!(
            device_setting(crate::hooks::AUTO_DOWNLOAD_SETTING).as_deref(),
            Some("1")
        );
        for (key, legacy) in [
            ("theme_preference", "Dark"),
            ("global_hotkey_key", "control+alt+B"),
            ("log_retention_days", "30"),
            (crate::hooks::AUTO_DOWNLOAD_SETTING, "0"),
        ] {
            assert_eq!(
                stored_setting(key).as_deref(),
                Some(legacy),
                "{key}: the write went to device_settings"
            );
            assert!(bir_core::rooms::device_setting(key).is_some(), "{key}");
        }
        // A delete leaves no legacy value to fall back to.
        delete_setting(&args(vec![s("theme_preference")])).unwrap();
        assert_eq!(theme(), HostValue::Null);
        // A cleared hotkey stays cleared: the device row wins.
        set_global_hotkey(&args(vec![s("")])).unwrap();
        assert_eq!(
            to_json(&system_info().unwrap())["global_hotkey"],
            serde_json::Value::Null
        );
        bir_core::log_files::remember_retention(bir_core::log_files::DEFAULT_RETENTION_DAYS);
    }

    // ---------- W3: the welcome names no account to the page ----------

    const WELCOME_SERVER: &str = "http://127.0.0.1:9";
    const A_ID: &str = "user-a-31c9";
    const A_EMAIL: &str = "Alma.Reyes@Example.test";
    const B_ID: &str = "user-b-77d2";
    const B_EMAIL: &str = "bayani@example.test";

    /// `body` with `user_id` (and `email`) as the host's saved sign-in, in a scratch file (keychain off).
    fn signed_in_as<R>(user_id: &str, email: &str, body: impl FnOnce() -> R) -> R {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("account.json");
        bir_core::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                ("BUWIZ_SERVER_URL", Some(WELCOME_SERVER)),
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(file.to_str().unwrap()),
                ),
            ],
            || {
                bir_core::account_session::save_stored(&bir_core::cloud_account::StoredAccount {
                    server_url: WELCOME_SERVER.into(),
                    access_token: "access".into(),
                    refresh_token: "refresh".into(),
                    access_expires_at_unix: i64::MAX / 2,
                    user_id: user_id.into(),
                    email: Some(email.into()),
                    offline: false,
                    last_refresh_unix: 1_000,
                    practice_confirmed_at_unix: 0,
                    practice: false,
                })
                .unwrap();
                body()
            },
        )
    }

    /// `body` with no saved sign-in.
    fn signed_out<R>(body: impl FnOnce() -> R) -> R {
        let dir = tempfile::tempdir().unwrap();
        bir_core::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                ("BUWIZ_SERVER_URL", Some(WELCOME_SERVER)),
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(dir.path().join("account.json").to_str().unwrap()),
                ),
            ],
            body,
        )
    }

    fn welcome() -> bool {
        truthy(crate::cloud_account::welcome_first_time())
    }

    /// No trace of A: neither the id nor the address, in any case.
    fn assert_no_trace_of_a(what: &str, text: &str) {
        let text = text.to_lowercase();
        for trace in [A_ID, A_EMAIL] {
            assert!(
                !text.contains(&trace.to_lowercase()),
                "{what} holds a trace of account A"
            );
        }
    }

    /// The device settings W3 keeps, and the list #417 kept: none of them the page's.
    const WELCOME_KEYS: [&str; 3] = [
        bir_core::welcome::OLD_WELCOMED_SETTING,
        bir_core::welcome::WELCOMED_HASHES_SETTING,
        bir_core::welcome::WELCOME_KEY_SETTING,
    ];

    /// W3: after A was welcomed, a page signed in as B reads nothing of A: every page setting's answer is free of
    /// A's id and address, and the welcome's own settings are refused, as the admin's secret is.
    #[test]
    fn a_page_signed_in_as_b_learns_nothing_about_a_from_any_page_readable_setting() {
        if crate::test_isolation::isolate() {
            return;
        }
        use_ephemeral_database();
        signed_in_as(A_ID, A_EMAIL, || assert!(welcome(), "A's first sign-in"));
        signed_in_as(B_ID, B_EMAIL, || {
            assert!(welcome(), "B's first sign-in");
            for key in PAGE_SETTING_KEYS {
                let answer = get_setting(&args(vec![s(key)]));
                assert_no_trace_of_a(key, &format!("{answer:?}"));
            }
            for key in WELCOME_KEYS {
                assert!(!PAGE_SETTING_KEYS.contains(&key), "{key} is the page's");
                let answer = get_setting(&args(vec![s(key)]));
                assert_no_trace_of_a(key, &format!("{answer:?}"));
                assert_refused(answer, "get_setting", key);
                assert_refused(
                    set_setting(&args(vec![s(key), s("[]")])),
                    "set_setting",
                    key,
                );
                assert_refused(delete_setting(&args(vec![s(key)])), "delete_setting", key);
            }
            // The verb answers B's own first time and nothing about anyone else.
            assert_eq!(
                crate::cloud_account::welcome_first_time().unwrap(),
                HostValue::Bool(false)
            );
        });
    }

    /// W3: true the first time an account signs in on this device, false after; another account has its own first
    /// time; with no account signed in, false and nothing recorded.
    #[test]
    fn welcome_first_time_answers_once_per_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        use_ephemeral_database();
        signed_out(|| assert!(!welcome(), "no account signed in"));
        assert_eq!(
            bir_core::rooms::device_setting(bir_core::welcome::WELCOMED_HASHES_SETTING),
            None,
            "nothing recorded with no account signed in"
        );
        signed_in_as(A_ID, A_EMAIL, || {
            assert!(welcome());
            assert!(!welcome());
        });
        signed_in_as(B_ID, B_EMAIL, || {
            assert!(welcome());
            assert!(!welcome());
        });
        signed_in_as(A_ID, A_EMAIL, || assert!(!welcome(), "A again"));
        // An account without a user id is known by its address, trimmed and in lower case.
        signed_in_as("", " Carmen@Example.test ", || assert!(welcome()));
        signed_in_as("", "carmen@example.test", || assert!(!welcome()));
    }

    /// W3 upgrade: #417's list of ids and addresses is dropped from `device_settings` and from the open
    /// database's settings, by the welcome check and by the launch.
    #[test]
    fn the_old_welcomed_list_is_dropped_from_both_stores() {
        if crate::test_isolation::isolate() {
            return;
        }
        use_ephemeral_database();
        let old = bir_core::welcome::OLD_WELCOMED_SETTING;
        let plant = || {
            let list = format!("[\"{A_ID}\",\"{}\"]", A_EMAIL.to_lowercase());
            bir_core::rooms::set_device_setting(old, &list).unwrap();
            with_database(|db| db.set_setting(old, &list).map_err(db_error)).unwrap();
            assert!(bir_core::rooms::device_setting(old).is_some());
            assert!(stored_setting(old).is_some());
        };
        plant();
        signed_in_as(B_ID, B_EMAIL, || assert!(welcome()));
        assert_eq!(
            bir_core::rooms::device_setting(old),
            None,
            "device_settings"
        );
        assert_eq!(stored_setting(old), None, "the open database");
        // The launch drops it too (prepare_launch), signed in or not.
        plant();
        crate::cloud_account::drop_old_welcomed_list();
        assert_eq!(
            bir_core::rooms::device_setting(old),
            None,
            "device_settings"
        );
        assert_eq!(stored_setting(old), None, "the open database");
    }

    /// W3: what the device keeps is HMAC-SHA256 of the account's key under this device's own random key: no id,
    /// no address, and another device's hash of the same account differs.
    #[test]
    fn the_stored_value_is_a_keyed_hash_not_the_id_or_email() {
        if crate::test_isolation::isolate() {
            return;
        }
        use_ephemeral_database();
        signed_in_as(A_ID, A_EMAIL, || assert!(welcome()));
        signed_in_as("", A_EMAIL, || assert!(welcome()));
        let read = |key| bir_core::rooms::device_setting(key).unwrap();
        let stored = read(bir_core::welcome::WELCOMED_HASHES_SETTING);
        assert_no_trace_of_a("the stored hashes", &stored);
        let device_key = hex_decode(&read(bir_core::welcome::WELCOME_KEY_SETTING));
        assert_eq!(device_key.len(), 32, "a 32-byte device key");
        let hashes: Vec<String> = serde_json::from_str(&stored).unwrap();
        assert_eq!(
            hashes,
            [
                bir_core::welcome::keyed_hash(&device_key, A_ID),
                bir_core::welcome::keyed_hash(&device_key, &A_EMAIL.to_lowercase()),
            ]
        );
        // Another device (its own store, so its own key) keeps another hash of A.
        use_ephemeral_database();
        signed_in_as(A_ID, A_EMAIL, || assert!(welcome()));
        let other: Vec<String> =
            serde_json::from_str(&read(bir_core::welcome::WELCOMED_HASHES_SETTING)).unwrap();
        assert_ne!(other[0], hashes[0], "the hash is keyed by the device");
    }

    fn hex_decode(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// A2 (#423's review, item 5): with `rooms/` on disk and `device.db`
    /// unreadable, the page's theme and the other device-setting writes still
    /// succeed (into the open database), and read back; the store is left as it
    /// was.
    #[test]
    fn setting_writes_go_through_when_the_device_store_is_unusable() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        bir_core::rooms::forget_ephemeral_device_store();
        let folder = tempfile::tempdir().unwrap();
        db::set_database_path_override(Some(folder.path().join("bir_data.db")));
        std::fs::create_dir_all(folder.path().join("rooms").join("x")).unwrap();
        let garbage = b"not a device store, and long enough to be read".to_vec();
        std::fs::write(folder.path().join("device.db"), &garbage).unwrap();

        set_setting(&args(vec![s("theme_preference"), s("Dark")])).unwrap();
        set_global_hotkey(&args(vec![s("control+alt+E")])).unwrap();
        // (Log retention's verb also prunes the log folder, which is not this test's: its write is the same call.)
        set_auto_update_download(&args(vec![HostValue::Bool(false)])).unwrap();
        assert_eq!(
            get_setting(&args(vec![s("theme_preference")])).unwrap(),
            s("Dark")
        );
        assert_eq!(stored_setting("theme_preference").as_deref(), Some("Dark"));
        assert_eq!(
            stored_setting("global_hotkey_key").as_deref(),
            Some("control+alt+E")
        );
        assert_eq!(
            device_setting(crate::hooks::AUTO_DOWNLOAD_SETTING).as_deref(),
            Some("0")
        );
        delete_setting(&args(vec![s("theme_preference")])).unwrap();
        assert_eq!(
            get_setting(&args(vec![s("theme_preference")])).unwrap(),
            HostValue::Null
        );
        assert_eq!(
            std::fs::read(folder.path().join("device.db")).unwrap(),
            garbage
        );

        db::set_database_path_override(None);
        bir_core::rooms::use_ephemeral_device_store();
    }

    /// #521 (3): a write through the page's verb while one of the open database's keys is still pending
    /// drains first, so the new value is the one the store keeps, and the key's pending mark is gone:
    /// a stale fallback value never overwrites what the person picked after the store recovered.
    #[test]
    fn a_write_while_a_key_is_pending_wins_over_the_stale_fallback() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        bir_core::rooms::forget_ephemeral_device_store();
        let folder = tempfile::tempdir().unwrap();
        db::set_database_path_override(Some(folder.path().join("bir_data.db")));
        let layout = bir_core::rooms::Layout::at(folder.path());
        drop(bir_core::rooms::DeviceStore::open(&layout).unwrap());
        let valid = std::fs::read(layout.device_db()).unwrap();
        std::fs::create_dir_all(folder.path().join("rooms").join("x")).unwrap();
        let garbage = b"not a device store, and long enough to be read".to_vec();
        std::fs::write(layout.device_db(), &garbage).unwrap();

        // The store is unreadable: Light falls back into the open database and is marked pending.
        set_setting(&args(vec![s("theme_preference"), s("Light")])).unwrap();
        assert_eq!(stored_setting("theme_preference").as_deref(), Some("Light"));

        // The store reads again (the person restores a valid copy), and the person now picks Dark.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(folder.path().join(format!("device.db{suffix}")));
        }
        bir_core::rooms::forget_ephemeral_device_store();
        std::fs::write(layout.device_db(), &valid).unwrap();
        set_setting(&args(vec![s("theme_preference"), s("Dark")])).unwrap();

        // The successful write itself dropped the key's mark: nothing stale is left to copy back.
        with_database(|db| {
            let mark = db
                .get_setting("device_settings_pending_copy")
                .ok()
                .flatten();
            assert!(
                mark.as_deref()
                    .unwrap_or("")
                    .split(',')
                    .all(|key| key != "theme_preference"),
                "the pending mark survived the successful write: {mark:?}"
            );
            Ok(())
        })
        .unwrap();
        // A later read with the database open runs the drain: nothing may overwrite Dark.
        with_database(|db| {
            assert_eq!(
                bir_core::rooms::device_setting_or("theme_preference", Some(db)).as_deref(),
                Some("Dark")
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(
            bir_core::rooms::device_setting("theme_preference").as_deref(),
            Some("Dark"),
            "the pending fallback value overwrote the newer write"
        );

        db::set_database_path_override(None);
        bir_core::rooms::use_ephemeral_device_store();
    }

    /// (b) The help desk admin's authenticator secret stays host-side: the
    /// page's read is refused, and the refusal carries no value.
    #[test]
    fn the_page_cannot_read_the_admin_authenticator_secret() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set(ADMIN_TOTP_SECRET, SECRET);
        let answer = get_setting(&args(vec![s(ADMIN_TOTP_SECRET)]));
        assert!(
            !format!("{answer:?}").contains(SECRET),
            "get_setting sent the admin authenticator secret"
        );
        assert_refused(answer, "get_setting", ADMIN_TOTP_SECRET);
        assert!(
            stored_setting(ADMIN_TOTP_SECRET).as_deref() == Some(SECRET),
            "the refused read changed the stored secret"
        );
    }

    /// (c) The page cannot rewrite the access mode.
    #[test]
    fn the_page_cannot_rewrite_the_access_mode() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        setup_solo(&args(vec![s(ROOT)])).unwrap();
        let answer = set_setting(&args(vec![s(ACCESS_MODE), s("helpdesk")]));
        assert_refused(answer, "set_setting", ACCESS_MODE);
        assert_eq!(stored_setting(ACCESS_MODE).as_deref(), Some("solo"));
        assert_eq!(state()["mode"], "solo");
        assert_eq!(state()["admin_root"], ROOT);
    }

    /// (d) The page cannot delete the admin's recovery key: the stored hash
    /// is the same afterwards, and the key it belongs to still works.
    #[test]
    fn the_page_cannot_delete_the_recovery_key() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let key = key_of(setup_helpdesk(&args(vec![s("0817")])));
        let before = stored_setting(RECOVERY_KEY_HASH);
        assert!(before.is_some(), "setup stores a recovery key hash");
        let answer = delete_setting(&args(vec![s(RECOVERY_KEY_HASH)]));
        assert_refused(answer, "delete_setting", RECOVERY_KEY_HASH);
        assert!(
            stored_setting(RECOVERY_KEY_HASH) == before,
            "the refused delete changed the stored recovery key hash"
        );
        assert!(truthy(use_recovery_key(&args(vec![s(&key)]))));
    }

    /// Each of the three verbs refuses every host setting, whatever is
    /// stored under it, and leaves the stored value as it was; so too a key
    /// that only looks like the page's.
    #[test]
    fn every_other_setting_is_refused_by_all_three_verbs() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        const STORED: &str = "stored-setting-P8D2";
        for key in [
            ACCESS_MODE,
            ADMIN_TIN_ROOT,
            ADMIN_PIN_HASH,
            ADMIN_TOTP_SECRET,
            RECOVERY_KEY_HASH,
            "Theme_Preference",
            " theme_preference",
        ] {
            set(key, STORED);
            let read = get_setting(&args(vec![s(key)]));
            assert!(
                !format!("{read:?}").contains(STORED),
                "get_setting sent the value of `{key}`"
            );
            assert_refused(read, "get_setting", key);
            assert_refused(
                set_setting(&args(vec![s(key), s("page-value")])),
                "set_setting",
                key,
            );
            assert_refused(delete_setting(&args(vec![s(key)])), "delete_setting", key);
            assert!(
                stored_setting(key).as_deref() == Some(STORED),
                "a refused verb changed `{key}`"
            );
        }
    }

    #[test]
    fn mac_login_answers_without_blocking_the_caller_off_macos() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        if mac_login_available() {
            return; // would show a real OS prompt
        }
        let future = module()
            .begin("mac_login", &args(vec![s("unlock")]))
            .expect("sync half");
        let answer = futures::executor::block_on(future).unwrap();
        assert_eq!(answer, HostValue::Bool(false));
    }

    // ---------- import: the host always opens the file dialog ----------

    /// A directory under the system temp dir, removed when this drops.
    struct ScratchDir(std::path::PathBuf);

    impl ScratchDir {
        fn new(label: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "bir-shell-import-{label}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ARCHIVE_TIN: &str = "98765432000000";

    fn new_taxpayer(tin_root: &str, name: &str) -> NewTaxpayer {
        NewTaxpayer {
            tin_root: tin_root.into(),
            name: name.into(),
            taxpayer_type: TaxpayerType::Corporation,
            birth_date: None,
            head_office: BranchFacts {
                rdo_code: "043".into(),
                registered_address: "2 Sample Road, Makati".into(),
                zip_code: "1200".into(),
                phone: "0280000001".into(),
                email: "books@example.com".into(),
            },
        }
    }

    /// A profile archive of `ARCHIVE_TIN` with one submission, exported
    /// from a database of its own.
    fn profile_archive(scratch: &ScratchDir) -> std::path::PathBuf {
        let source = Database::open_ephemeral().unwrap();
        source
            .create_taxpayer(new_taxpayer("987654320", "Archived Holdings Inc"))
            .unwrap();
        source
            .save_submission(bir_core::db::Submission {
                id: None,
                tin: ARCHIVE_TIN.into(),
                form_type: "1702Q".into(),
                period: "2026Q1".into(),
                status: "Draft".into(),
                form_data: Default::default(),
                submitted_at: None,
                filename: None,
                created_at: None,
                updated_at: None,
            })
            .unwrap();
        let archive = scratch.path().join("profile.zip");
        bir_core::export::export_profile_data(&source, ARCHIVE_TIN, &archive, None).unwrap();
        archive
    }

    fn archive_imported() -> bool {
        with_database(|db| {
            Ok(db
                .get_profile_by_tin(ARCHIVE_TIN)
                .map_err(db_error)?
                .is_some())
        })
        .unwrap()
    }

    /// The page cannot choose the file. The registered verb refuses a call
    /// with any argument, a path included, before a dialog opens, and
    /// imports nothing; `import_archive_from` is no verb at all.
    #[test]
    fn import_archive_refuses_any_argument() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("refused");
        let archive = profile_archive(&scratch);
        let module = module();
        assert!(module.has("import_archive"));
        assert!(!module.has("import_archive_from"), "not a verb");
        // The path first: a verb that took it would import it here instead
        // of falling through to a dialog.
        for argument in [
            s(&archive.display().to_string()),
            HostValue::Null,
            HostValue::Bool(true),
        ] {
            match module.begin("import_archive", &args(vec![argument])) {
                Ok(_) => panic!("import_archive answered a call with an argument"),
                Err(refusal) => assert_eq!(
                    refusal.message(),
                    "import_archive takes no path; the host opens the file dialog"
                ),
            }
            assert!(!archive_imported(), "a refused call imported the archive");
        }
    }

    #[test]
    fn import_archive_from_refuses_a_client_session() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("client-refused");
        let archive = profile_archive(&scratch);
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, "111222333"))
            .unwrap();
        let error = import_archive_from(&archive).unwrap_err();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(error.message(), crate::client_session::ADD_PROFILE_REFUSED);
        assert!(!archive_imported(), "a refused import added the profile");
    }

    /// #523: every import — a profile archive's included — first leaves a
    /// safety copy of the database as it was, so the import can be undone.
    /// RED until the profile branch saves one.
    #[test]
    fn import_archive_from_a_client_session_merges_an_existing_profile() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("client-existing");
        let archive = scratch.path().join("existing.zip");
        with_database(|db| {
            bir_core::export::export_profile_data(db, TIN, &archive, None)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
        let answer = import_archive_from(&archive).unwrap();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(to_json(&answer)["kind"], "profile");
    }

    #[test]
    fn import_archive_from_a_client_session_still_refuses_a_database_restore() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("client-database");
        let archive = scratch.path().join("database.zip");
        with_database(|db| {
            bir_core::export::export_database_zip(db, &archive)
                .map_err(|error| HostError::new(error.to_string()))
        })
        .unwrap();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
        let error = import_archive_from(&archive).unwrap_err();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(
            error.message(),
            crate::client_session::RESTORE_DATABASE_REFUSED
        );
    }

    /// `import_archive_from` imports a profile archive into the open
    /// database, and answers `invalid` for a zip that is neither export.
    #[test]
    fn import_archive_from_imports_a_profile_archive() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("profile");
        let archive = profile_archive(&scratch);
        assert_eq!(
            to_json(&import_archive_from(&archive).unwrap())["kind"],
            serde_json::json!("profile")
        );
        with_database(|db| {
            let profile = db
                .get_profile_by_tin(ARCHIVE_TIN)
                .map_err(db_error)?
                .expect("the imported profile");
            assert_eq!(profile.full_name, "Archived Holdings Inc");
            let submissions = db.list_submissions_for_tin(ARCHIVE_TIN).map_err(db_error)?;
            assert_eq!(submissions.len(), 1);
            assert_eq!(submissions[0].form_type, "1702Q");
            Ok(())
        })
        .unwrap();

        let other = scratch.path().join("other.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&other).unwrap());
        zip.start_file("notes.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"not an export").unwrap();
        zip.finish().unwrap();
        assert_eq!(
            to_json(&import_archive_from(&other).unwrap()),
            serde_json::json!({ "kind": "invalid" })
        );
    }

    /// The Settings all-profiles backup puts each profile under
    /// `Profiles/<TIN>/`: `import_archive_from` reads every profile in it,
    /// not just a top-level `profile.json`.
    #[test]
    fn import_archive_from_imports_a_combined_archive() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("combined");
        let source = Database::open_ephemeral().unwrap();
        source
            .create_taxpayer(new_taxpayer("111222333", "First Combined Corp"))
            .unwrap();
        source
            .create_taxpayer(new_taxpayer("444555666", "Second Combined Corp"))
            .unwrap();
        let archive = scratch.path().join("all-profiles.zip");
        bir_core::export::export_all_profiles_data(&source, &archive).unwrap();
        drop(source);
        assert_eq!(
            to_json(&import_archive_from(&archive).unwrap())["kind"],
            serde_json::json!("profile")
        );
        with_database(|db| {
            for (tin, name) in [
                ("11122233300000", "First Combined Corp"),
                ("44455566600000", "Second Combined Corp"),
            ] {
                let profile = db
                    .get_profile_by_tin(tin)
                    .map_err(db_error)?
                    .unwrap_or_else(|| panic!("the imported profile for {tin}"));
                assert_eq!(profile.full_name, name);
            }
            Ok(())
        })
        .unwrap();
    }

    /// `import_archive_from` replaces the open database with a database
    /// archive, after a safety copy of the file it replaces. That path
    /// writes the app's database file and reads its key, so it runs in a
    /// child test process whose `BIR_DATABASE_PATH` is a scratch file and
    /// whose `EBIR_TEST_ENV` keeps the key off the keychain: never the live
    /// database.
    #[test]
    fn a_profile_import_leaves_a_safety_copy() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_PROFILE_COPY_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            let file = scratch.join("bir_data.db");
            assert_eq!(db::app_database_path(), file, "the scratch database");
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-copy-inputs");
            let archive = profile_archive(&inputs);
            assert_eq!(
                to_json(&import_archive_from(&archive).unwrap())["kind"],
                serde_json::json!("profile")
            );
            let copies: Vec<String> = std::fs::read_dir(&scratch)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.safety-"))
                .collect();
            assert_eq!(copies.len(), 1, "one safety copy: {copies:?}");
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-profile-copy");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::a_profile_import_leaves_a_safety_copy",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the profile-copy child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran"
        );
    }

    /// Setting up the authenticator answers the key alone and writes no file:
    /// an empty temporary folder stays empty.
    #[test]
    fn the_authenticator_key_comes_without_a_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = ScratchDir::new("authenticator");
        let folder = scratch.path();
        let temp = ["TMPDIR", "TMP", "TEMP"].map(|name| (name, Some(folder)));
        let answer = bir_core::test_env::with_vars(temp, || {
            assert_eq!(std::env::temp_dir(), folder);
            generate_totp_secret(&args(vec![HostValue::from("Buwiz Forms admin")])).unwrap()
        });
        let answer = to_json(&answer);
        let key = answer["secret"].as_str().expect("the key");
        assert_eq!(answer, serde_json::json!({ "secret": key }), "nothing else");
        assert!(key.len() >= 32, "a whole key");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0, "no file");
    }

    /// #523: only the newest three safety copies per account are kept; the
    /// older ones go, by the stamp's number — never the string, which orders
    /// 9 before 10.
    #[test]
    fn only_the_newest_three_safety_copies_are_kept() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = ScratchDir::new("prune-copies");
        for stamp in [9u64, 10, 11, 12, 13] {
            std::fs::write(
                scratch.path().join(format!("bir_data.safety-{stamp}.db")),
                b"x",
            )
            .unwrap();
        }
        std::fs::write(scratch.path().join("bir_data.db"), b"x").unwrap();
        prune_safety_copies(scratch.path(), None);
        let mut left: Vec<String> = std::fs::read_dir(scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("bir_data.safety-"))
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "bir_data.safety-11.db".to_string(),
                "bir_data.safety-12.db".to_string(),
                "bir_data.safety-13.db".to_string()
            ],
            "the newest three stay"
        );
    }

    /// #523: Undo this import puts back the data from before the import
    /// exactly, and first keeps the current data as a safety copy itself, so
    /// the undo can be undone.
    #[test]
    fn undo_last_import_puts_back_the_pre_import_data() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_ROUNDTRIP_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(
                db::app_database_path(),
                scratch.join("bir_data.db"),
                "the scratch database"
            );
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-inputs");
            let archive = profile_archive(&inputs);
            import_archive_from(&archive).unwrap();
            assert!(archive_imported(), "the import ran");
            undo_last_import(&args(vec![])).unwrap();
            assert!(
                !archive_imported(),
                "the archived profile is gone after the undo"
            );
            assert!(
                profile_names().contains(&"Example Trading Corp".to_string()),
                "what was there before is back: {:?}",
                profile_names()
            );
            // The undo itself can be undone: the copy it made first is there.
            let copies: Vec<String> = std::fs::read_dir(&scratch)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.safety-"))
                .collect();
            assert!(copies.len() >= 2, "the undo kept a copy first: {copies:?}");
            undo_last_import(&args(vec![])).unwrap();
            assert!(
                archive_imported(),
                "the undo of the undo brings the import back"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-roundtrip");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_last_import_puts_back_the_pre_import_data",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the undo child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran"
        );
    }

    /// The undo must work while another connection holds the database open, the
    /// way the open room does in the running app: Windows refuses to rename over
    /// a file with open handles (os error 32), so restoring the copy by replacing
    /// the file fails there.
    #[test]
    fn undo_last_import_with_the_database_held_open() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_HELD_OPEN_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(
                db::app_database_path(),
                scratch.join("bir_data.db"),
                "the scratch database"
            );
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-held-inputs");
            let archive = profile_archive(&inputs);
            import_archive_from(&archive).unwrap();
            assert!(archive_imported(), "the import ran");
            // The running app's room holds the database open across the undo; a
            // second live connection stands in for it.
            let held = rusqlite::Connection::open(scratch.join("bir_data.db")).unwrap();
            undo_last_import(&args(vec![])).unwrap();
            drop(held);
            assert!(
                !archive_imported(),
                "the archived profile is gone after the undo"
            );
            assert!(
                profile_names().contains(&"Example Trading Corp".to_string()),
                "what was there before is back: {:?}",
                profile_names()
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-held-open");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_last_import_with_the_database_held_open",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the undo child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran"
        );
    }

    /// #523: the undo is refused while one of the account's returns is being
    /// sent, with a plain sentence — and with the send finished the same undo
    /// runs, the positive control that the refusal really is the send.
    #[test]
    fn undo_last_import_during_a_send_is_refused() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_BUSY_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(
                db::app_database_path(),
                scratch.join("bir_data.db"),
                "the scratch database"
            );
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-busy-inputs");
            let archive = profile_archive(&inputs);
            import_archive_from(&archive).unwrap();
            assert!(archive_imported(), "the import ran");
            let key = bir_core::background_cron::room_job_key(
                &crate::open_room::job_key_prefix(),
                "job:undo-race",
            );
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .insert(key.clone());
            match undo_last_import(&args(vec![])) {
                Ok(_) => panic!("the undo swapped under a send"),
                Err(error) => assert!(
                    error.message().contains("A return is being sent"),
                    "{}",
                    error.message()
                ),
            }
            assert!(archive_imported(), "the refused undo changed nothing");
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .remove(&key);
            undo_last_import(&args(vec![])).expect("the positive control undoes");
            assert!(!archive_imported(), "the undo puts the data back");
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-busy");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_last_import_during_a_send_is_refused",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the undo-busy child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran"
        );
    }

    /// #523: a restored database is never a queue the worker may send. The way-back copy here
    /// holds a queued 2551Q; after Undo the row is a Draft with the person-facing reason before
    /// the worker is started, so its first tick makes no transport call.
    #[test]
    fn undo_gives_back_restored_queued_returns_before_sending_resumes() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_QUEUED_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(db::app_database_path(), scratch.join("bir_data.db"));
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let _end = EngineEnd;
                    let mut profile = demo_profile();
                    profile.tax_elections.push(bir_core::profile::TaxElectionHistory {
                        taxable_year: 2024,
                        election: bir_core::profile::IncomeTaxElection::GraduatedUnspecified,
                        elected_at: chrono::NaiveDateTime::default(),
                        source_form: "2551Qv2018".to_string(),
                    });
                    profile.ensure_profile_version_ledger();
                    with_database(|db| {
                        db.save_profile(profile.clone()).map_err(db_error)?;
                        let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
                        draft.item_13_election = bir_core::forms::form_2551q::Item13Election::Graduated;
                        draft.transition_to_queued().map_err(|errors| HostError::new(format!("{errors:?}")))?;
                        db.save_queued_2551q_draft_and_election(&draft).map_err(db_error)?;
                        Ok(())
                    }).unwrap();
                    let inputs = ScratchDir::new("undo-queued-inputs");
                    let archive = profile_archive(&inputs);
                    import_archive_from(&archive).unwrap();
                    undo_last_import(&args(vec![])).unwrap();
                    let stored = with_database(|db| {
                        db.get_2551q_draft(&profile.tin.full(), 2024, 1).map_err(db_error)
                    }).unwrap().expect("the restored 2551Q");
                    assert_eq!(stored.status, bir_core::forms::FilingStatus::Draft);
                    assert_eq!(stored.last_error.as_deref(), Some(bir_core::import::RESTORED_QUEUED_RETURN_NOTE));
                    let send = crate::send_state::send_state(&crate::send_state::facts_of_2551q(&stored, false)).expect("the visible send line");
                    assert_eq!(send.stage, "refused");
                    assert!(send.line.contains("was not sent"), "{}", send.line);
                    assert!(send.line.contains("queue it again"), "{}", send.line);

                    bir_core::background_cron::reset_token_transport_counts();
                    bir_core::background_cron::use_token_fetching_transport(true);
                    let handle = open_database_slot().unwrap();
                    start_submission_worker(handle);
                    wake_submission_worker();
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    assert_eq!(bir_core::background_cron::token_transport_counts(), (0, 0));
                    bir_core::background_cron::use_token_fetching_transport(false);
                }).join().expect("the undo engine");
            });
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-queued");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_gives_back_restored_queued_returns_before_sending_resumes",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "the undo-queued child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: a failed way-back copy never deletes the live database first. The injected failure
    /// is at the install copy itself; the post-import file still opens with both profiles, and
    /// the same undo succeeds once the injection is gone.
    #[test]
    fn undo_install_copy_failure_leaves_the_live_database_as_it_is() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_COPY_FAIL_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(db::app_database_path(), scratch.join("bir_data.db"));
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-copy-fail-inputs");
            let archive = profile_archive(&inputs);
            import_archive_from(&archive).unwrap();
            assert!(archive_imported());
            FAIL_NEXT_UNDO_INSTALL_COPY.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("Could not put the copy back"),
                "{}",
                error.message()
            );
            assert!(
                error.message().contains("left as it is"),
                "{}",
                error.message()
            );
            assert!(
                archive_imported(),
                "the live post-import database is still there"
            );
            assert!(profile_names().contains(&"Example Trading Corp".to_string()));
            assert!(
                scratch.join("bir_data.db").is_file(),
                "the live file was not deleted"
            );
            undo_last_import(&args(vec![])).expect("the positive control undoes");
            assert!(!archive_imported());
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-copy-fail");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_install_copy_failure_leaves_the_live_database_as_it_is",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "the copy-failure child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: a failed profile merge removes only the safety copy that call made; a copy already
    /// there is never mistaken for it or deleted.
    #[test]
    fn a_failed_profile_import_removes_only_its_own_safety_copy() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_PROFILE_COPY_FAIL_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(db::app_database_path(), scratch.join("bir_data.db"));
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Example Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            for stamp in 1..=3 {
                std::fs::copy(
                    scratch.join("bir_data.db"),
                    scratch.join(format!("bir_data.safety-{stamp}.db")),
                )
                .unwrap();
            }
            let broken = scratch.join("broken.zip");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&broken).unwrap());
            zip.start_file("profile.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, b"not json").unwrap();
            zip.finish().unwrap();
            assert!(import_archive_from(&broken).is_err());
            let mut copies: Vec<String> = std::fs::read_dir(&scratch)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.safety-"))
                .collect();
            copies.sort();
            assert_eq!(
                copies,
                vec![
                    "bir_data.safety-1.db".to_string(),
                    "bir_data.safety-2.db".to_string(),
                    "bir_data.safety-3.db".to_string()
                ],
                "the pre-existing copies stay and the failed call's copy is gone: {copies:?}"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("profile-copy-fail");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::a_failed_profile_import_removes_only_its_own_safety_copy",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "the profile-copy-failure child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: an interrupted safety copy never becomes a truncated newest copy: the failure is
    /// injected after bytes are written, and neither the target nor its temporary sibling stays.
    #[test]
    fn a_failed_safety_copy_is_never_published() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_COPY_NOT_PUBLISHED_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            let source = scratch.join("source.db");
            let target = scratch.join("bir_data.safety-9.db");
            std::fs::write(&source, b"more than zero bytes").unwrap();
            FAIL_COMPLETED_COPY_AFTER_WRITE.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(copy_completed(&source, &target).is_err());
            assert!(!target.exists(), "no partial target");
            let left: Vec<String> = std::fs::read_dir(&scratch)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains(".tmp-"))
                .collect();
            assert!(left.is_empty(), "no temporary copy published: {left:?}");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o640)).unwrap();
                copy_completed(&source, &target).unwrap();
                assert_eq!(
                    std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
                    0o640,
                    "the complete copy keeps the database file's permissions"
                );
            }
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("copy-not-published");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::a_failed_safety_copy_is_never_published",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "the copy-not-published child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: a same-second stamp never overwrites a safety copy already there; the next free
    /// stamp names the new copy, exactly as undo's collision loop does.
    #[test]
    fn a_safety_copy_name_skips_stamps_already_in_use() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = ScratchDir::new("copy-name-collision");
        std::fs::write(scratch.path().join("bir_data.safety-10.db"), b"old").unwrap();
        std::fs::write(scratch.path().join("bir_data.safety-11.db"), b"old").unwrap();
        assert_eq!(
            fresh_safety_copy_path(scratch.path(), 10),
            scratch.path().join("bir_data.safety-12.db")
        );
    }

    /// #523: a backward clock can make the copy just taken look oldest by stamp. Pruning keeps
    /// that copy and deletes the next eldest instead.
    #[test]
    fn pruning_never_deletes_the_copy_just_taken_after_a_backward_clock_step() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = ScratchDir::new("prune-backward-clock");
        for stamp in [20u64, 21, 22, 23] {
            std::fs::write(
                scratch.path().join(format!("bir_data.safety-{stamp}.db")),
                b"x",
            )
            .unwrap();
        }
        let just_taken = scratch.path().join("bir_data.safety-10.db");
        std::fs::write(&just_taken, b"new").unwrap();
        prune_safety_copies(scratch.path(), Some(&just_taken));
        assert!(just_taken.exists(), "the copy just taken stays");
        assert!(
            !scratch.path().join("bir_data.safety-20.db").exists(),
            "the eldest unprotected copy goes"
        );
    }

    /// #523: with no copy on the device the undo is refused in plain words,
    /// and nothing changes.
    #[test]
    fn undo_last_import_without_a_copy_is_refused() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_NO_COPY_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            assert_eq!(db::app_database_path(), scratch.join("bir_data.db"));
            setup();
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("no copy") || error.message().contains("Nothing to undo"),
                "{}",
                error.message()
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-no-copy");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_last_import_without_a_copy_is_refused",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("BIR_DATABASE_PATH", scratch.path().join("bir_data.db"))
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .status()
            .unwrap();
        assert!(status.success(), "the no-copy child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// Final follow-up A: a failure after the database import's copy record is written
    /// rolls back both halves of that record before the call returns.
    #[test]
    fn final_cut2_restore_placeholder_failure_rolls_back_copy_record() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let inputs = ScratchDir::new("cut2a-profile-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            let data = db::app_database_path().parent().unwrap().to_path_buf();
            let record_path = data.join(".bir_data.last-safety-copy");
            let record_before = std::fs::read_to_string(&record_path).unwrap();
            let archive = good_database_archive(&scratch);
            let db_path = db::app_database_path();
            let staged = bir_core::import::stage_database_zip(&archive, &db_path).unwrap();
            FAIL_NEXT_DATABASE_RESTORE_PLACEHOLDER_SWAP
                .store(true, std::sync::atomic::Ordering::SeqCst);

            assert!(restore_staged_database(staged, &db_path, 9).is_err());
            assert!(
                !data.join("bir_data.safety-9.db").exists(),
                "the copy this failed restore created is gone"
            );
            assert_eq!(
                std::fs::read_to_string(&record_path).unwrap(),
                record_before,
                "the previous last-import record is back"
            );
            assert!(profile_names().contains(&"Archived Holdings Inc".to_string()));
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "final_cut2_restore_placeholder_failure_rolls_back_copy_record",
            &ScratchDir::new("cut2a-restore-record"),
        );
    }

    /// Final follow-up A control: pruning can thin old copies, but never the copy the
    /// last-import record names, even when it has the oldest stamp.
    #[test]
    fn final_cut2_pruning_never_deletes_the_recorded_copy() {
        if crate::test_isolation::isolate() {
            return;
        }
        let scratch = ScratchDir::new("cut2a-prune-recorded");
        for stamp in 1..=4 {
            std::fs::write(
                scratch.path().join(format!("bir_data.safety-{stamp}.db")),
                format!("copy {stamp}"),
            )
            .unwrap();
        }
        std::fs::write(
            scratch.path().join(".bir_data.last-safety-copy"),
            "bir_data.safety-1.db\n",
        )
        .unwrap();
        prune_safety_copies(
            scratch.path(),
            Some(&scratch.path().join("bir_data.safety-4.db")),
        );
        assert!(scratch.path().join("bir_data.safety-1.db").is_file());
        assert!(scratch.path().join("bir_data.safety-4.db").is_file());
    }

    /// Final follow-up B: if the undo placeholder swap fails, the live database is still
    /// the live database — no restore mark and no worker demotion of its queued row.
    #[test]
    fn final_cut2_undo_placeholder_failure_clears_mark_and_keeps_live_queue() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let mut profile = demo_profile();
            profile
                .tax_elections
                .push(bir_core::profile::TaxElectionHistory {
                    taxable_year: 2024,
                    election: bir_core::profile::IncomeTaxElection::GraduatedUnspecified,
                    elected_at: chrono::NaiveDateTime::default(),
                    source_form: "2551Qv2018".to_string(),
                });
            profile.ensure_profile_version_ledger();
            with_database(|db| {
                db.save_profile(profile.clone()).map_err(db_error)?;
                let mut draft =
                    bir_core::forms::form_2551q::Form2551QDraft::new_from_effective_profile(
                        &profile, 2024, 1,
                    );
                draft.item_13_election = bir_core::forms::form_2551q::Item13Election::Graduated;
                draft
                    .transition_to_queued()
                    .map_err(|errors| HostError::new(format!("{errors:?}")))?;
                db.save_queued_2551q_draft_and_election(&draft)
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("cut2b-profile-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            let before = with_database(|db| {
                db.get_2551q_draft(&profile.tin.full(), 2024, 1)
                    .map_err(db_error)
            })
            .unwrap()
            .expect("the live queued 2551Q");
            assert_eq!(before.status, bir_core::forms::FilingStatus::Queued);
            FAIL_NEXT_UNDO_PLACEHOLDER_SWAP.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(undo_last_import(&args(vec![])).is_err());
            let db_path = db::app_database_path();
            assert!(
                !bir_core::restore_guard::restored_rows_pending(&db_path),
                "no restored-rows mark survives the failed placeholder swap"
            );

            let job_key = bir_core::background_cron::room_job_key(
                &bir_core::background_cron::fixed_room_key(),
                &bir_core::background_cron::submission_job_key(
                    "2551Q",
                    &profile.tin.full(),
                    2024,
                    None,
                    Some(1),
                ),
            );
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .insert(job_key.clone());
            let handle = open_database_slot().unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(bir_core::background_cron::run_queue_tick(handle));
            runtime.shutdown_timeout(std::time::Duration::from_millis(0));
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .remove(&job_key);
            let after = with_database(|db| {
                db.get_2551q_draft(&profile.tin.full(), 2024, 1)
                    .map_err(db_error)
            })
            .unwrap()
            .expect("the live queued 2551Q after the tick");
            assert_eq!(after.status, bir_core::forms::FilingStatus::Queued);
            assert_eq!(after.submission_claim_token, before.submission_claim_token);
            assert_eq!(after.submission_claimed_at, before.submission_claimed_at);
            assert_eq!(
                after.submission_put_started_at,
                before.submission_put_started_at
            );
            assert_eq!(after.relay_pending, before.relay_pending);
            assert_eq!(after.last_error, before.last_error);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "final_cut2_undo_placeholder_failure_clears_mark_and_keeps_live_queue",
            &ScratchDir::new("cut2b-undo-mark"),
        );
    }

    /// Final review cut 1: a database import's own safety copy is the copy Undo uses,
    /// even when an earlier profile import wrote the record first.
    #[test]
    fn final_cut_database_import_records_the_copy_undo_uses() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let inputs = ScratchDir::new("cut1-profile-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("111222333", "Edited Before Database Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let archive = good_database_archive(&scratch);
            import_archive_from(&archive).unwrap();
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            undo_last_import(&args(vec![])).unwrap();
            let names = profile_names();
            assert!(
                names.contains(&"Edited Before Database Corp".to_string()),
                "the edit just before the database import is back: {names:?}"
            );
            assert!(
                names.contains(&"Archived Holdings Inc".to_string()),
                "the earlier profile import is part of that state: {names:?}"
            );
            assert!(
                !names.contains(&"Restored Holdings Inc".to_string()),
                "the database archive itself is undone: {names:?}"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "final_cut_database_import_records_the_copy_undo_uses",
            &ScratchDir::new("cut1-record"),
        );
    }

    /// Final review cut 2: a failed database restore does not leave its own copy behind,
    /// and pruning can never delete the copy the record still names.
    #[test]
    fn final_cut_failed_database_restore_removes_its_copy_and_protects_the_record() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let data = db::app_database_path().parent().unwrap().to_path_buf();
            let db_path = db::app_database_path();
            with_database(|db| db.checkpoint().map_err(db_error)).unwrap();
            for stamp in 1..=3 {
                std::fs::copy(&db_path, data.join(format!("bir_data.safety-{stamp}.db"))).unwrap();
            }
            std::fs::write(
                data.join(".bir_data.last-safety-copy"),
                "bir_data.safety-1.db\n",
            )
            .unwrap();
            let archive = good_database_archive(&scratch);
            let staged = bir_core::import::stage_database_zip(&archive, &db_path).unwrap();
            std::fs::remove_file(staged.path()).unwrap();

            assert!(restore_staged_database(staged, &db_path, 9).is_err());
            assert!(
                data.join("bir_data.safety-1.db").is_file(),
                "the recorded copy survives pruning"
            );
            assert!(
                !data.join("bir_data.safety-9.db").exists(),
                "the failed restore's own copy is removed"
            );
            assert_eq!(
                std::fs::read_to_string(data.join(".bir_data.last-safety-copy")).unwrap(),
                "bir_data.safety-1.db\n",
                "the earlier record is restored"
            );
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "final_cut_failed_database_restore_removes_its_copy_and_protects_the_record",
            &ScratchDir::new("cut2-failed-restore"),
        );
    }

    /// Final review cut 3: the durable mark is written before the live connection is
    /// swapped away; when that write fails, rooms mode is still open on the data it had.
    #[test]
    fn final_cut_mark_write_failure_leaves_the_room_open_on_live_data() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_MARK_WRITE_FAIL_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            let _turn = crate::session::test_turn();
            crate::open_room::reset_for_tests();
            crate::session::reset_for_tests();
            bir_core::db::set_open_room_database(None);
            bir_core::platform::set_device_dir_override(Some(scratch.clone()));
            let layout = bir_core::rooms::Layout::at(&scratch);
            std::fs::create_dir_all(layout.device_dir()).unwrap();
            crate::account_gate::set_unlocked(true);
            crate::session::open_legacy_in_place_for_test(
                &layout,
                "user-a".into(),
                "example.test".into(),
            )
            .unwrap();
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("cut3-profile-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            let db_path = db::app_database_path();
            let record_before =
                std::fs::read_to_string(safety_copy_record_path(db_path.parent().unwrap()))
                    .unwrap();
            FAIL_NEXT_RESTORE_MARK_WRITE.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("Could not mark"),
                "{}",
                error.message()
            );
            let names = profile_names();
            assert!(
                names.contains(&"Archived Holdings Inc".to_string()),
                "the live post-import data is still open: {names:?}"
            );
            assert!(
                names.contains(&"Kept Trading Corp".to_string()),
                "the original profile is still open too: {names:?}"
            );
            assert!(
                !bir_core::restore_guard::restored_rows_pending(&db_path),
                "a failed undo leaves no demotion mark on the live database"
            );
            assert_eq!(
                std::fs::read_to_string(safety_copy_record_path(db_path.parent().unwrap()))
                    .unwrap(),
                record_before,
                "the failed undo restores the previous copy record rather than leaving its own"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("cut3-mark-write");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::final_cut_mark_write_failure_leaves_the_room_open_on_live_data",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .status()
            .unwrap();
        assert!(status.success(), "the mark-write-failure child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: every restored row with send evidence is restore-held; only a plain row demotes.
    #[test]
    fn undo_preserves_send_evidence_and_demotes_plain_rows_before_sending_resumes() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let started = serde_json::json!({
                "status":"Queued",
                "submission_claim_token":"started-token",
                "submission_claimed_at":"2026-06-01T00:00:00Z",
                "submission_claim_lease_until":"2999-06-01T00:05:00Z",
                "submission_put_started_at":"2026-06-01T00:01:00Z",
                "relay_pending":true,
                "last_error":"outcome pending sentinel"
            })
            .to_string();
            let expired = serde_json::json!({
                "status":"Queued",
                "submission_claim_token":"expired-token",
                "submission_claimed_at":"2020-06-01T00:00:00Z",
                "submission_claim_lease_until":"2020-06-01T00:05:00Z",
                "relay_pending":false,
                "last_error":"expired claim sentinel"
            })
            .to_string();
            insert_draft(
                "2551Q",
                2026,
                Some(1),
                "Queued",
                &started,
                "2026-06-01 00:00:00",
            );
            insert_draft(
                "2551Q",
                2026,
                Some(2),
                "Queued",
                &expired,
                "2026-06-01 00:00:00",
            );
            insert_draft(
                "2551Q",
                2026,
                Some(3),
                "Queued",
                "{\"status\":\"Queued\"}",
                "2026-06-01 00:00:00",
            );
            let inputs = ScratchDir::new("undo-send-started-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            undo_last_import(&args(vec![])).unwrap();
            let rows = draft_rows("2551Q", 2026);
            assert_eq!(rows.len(), 3, "{rows:?}");
            let started_row: serde_json::Value = serde_json::from_str(&rows[0].2).unwrap();
            assert_eq!(rows[0].1, "Queued");
            assert_eq!(started_row["submission_claim_token"], "started-token");
            assert_eq!(
                started_row["submission_put_started_at"],
                "2026-06-01T00:01:00Z"
            );
            assert_eq!(started_row["relay_pending"], true);
            assert_eq!(started_row["last_error"], "outcome pending sentinel");
            let expired_row: serde_json::Value = serde_json::from_str(&rows[1].2).unwrap();
            assert_eq!(rows[1].1, "Queued", "{expired_row:?}");
            assert_eq!(expired_row["restored_send_hold"], true);
            assert_eq!(expired_row["submission_claim_token"], "expired-token");
            let plain_row: serde_json::Value = serde_json::from_str(&rows[2].2).unwrap();
            assert_eq!(rows[2].1, "Draft", "{plain_row:?}");
            assert_eq!(
                plain_row["submission_error"],
                bir_core::import::RESTORED_QUEUED_RETURN_NOTE
            );
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let handle = open_database_slot().unwrap();
            start_submission_worker(handle);
            wake_submission_worker();
            std::thread::sleep(std::time::Duration::from_millis(1200));
            assert_eq!(bir_core::background_cron::token_transport_counts(), (0, 0));
            bir_core::background_cron::use_token_fetching_transport(false);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "undo_preserves_send_evidence_and_demotes_plain_rows_before_sending_resumes",
            &ScratchDir::new("undo-send-started"),
        );
    }

    /// #523: a room reopen failure cannot skip demotion or make the pause decision on the
    /// wrong slot: the restored file itself is made safe before the recovery error returns.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn undo_demotes_the_restored_file_before_a_reopen_failure_returns() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_REOPEN_FAIL_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            let _turn = crate::session::test_turn();
            crate::open_room::reset_for_tests();
            crate::session::reset_for_tests();
            bir_core::db::set_open_room_database(None);
            bir_core::platform::set_device_dir_override(Some(scratch.clone()));
            let layout = bir_core::rooms::Layout::at(&scratch);
            std::fs::create_dir_all(layout.device_dir()).unwrap();
            crate::account_gate::set_unlocked(true);
            crate::session::open_legacy_in_place_for_test(
                &layout,
                "user-a".into(),
                "example.test".into(),
            )
            .unwrap();
            insert_draft(
                "2551Q",
                2026,
                Some(1),
                "Queued",
                "{\"status\":\"Queued\"}",
                "2026-06-01 00:00:00",
            );
            let inputs = ScratchDir::new("undo-reopen-fail-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            FAIL_NEXT_RESTORE_REOPEN.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("could not be reopened"),
                "{}",
                error.message()
            );
            assert!(
                !error.message().contains("could not be made safe"),
                "{}",
                error.message()
            );
            let conn = rusqlite::Connection::open(layout.legacy_database()).unwrap();
            let (status, data_json): (String, String) = conn
                .query_row(
                    "SELECT status, data_json FROM form_drafts WHERE form_code = '2551Q' AND taxable_year = 2026",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(status, "Draft");
            let value: serde_json::Value = serde_json::from_str(&data_json).unwrap();
            assert_eq!(
                value["submission_error"],
                bir_core::import::RESTORED_QUEUED_RETURN_NOTE
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-reopen-fail");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::undo_demotes_the_restored_file_before_a_reopen_failure_returns",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .status()
            .unwrap();
        assert!(status.success(), "the undo-reopen-failure child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: when the copy never went in, no recovery failure may make the error claim that
    /// it did. The live database remains what it was.
    #[test]
    fn a_failed_undo_install_never_says_the_database_was_put_back() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_UNDO_FAILED_INSTALL_REOPEN_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            let scratch = std::path::PathBuf::from(scratch);
            let _turn = crate::session::test_turn();
            crate::open_room::reset_for_tests();
            crate::session::reset_for_tests();
            bir_core::db::set_open_room_database(None);
            bir_core::platform::set_device_dir_override(Some(scratch.clone()));
            let layout = bir_core::rooms::Layout::at(&scratch);
            std::fs::create_dir_all(layout.device_dir()).unwrap();
            crate::account_gate::set_unlocked(true);
            crate::session::open_legacy_in_place_for_test(
                &layout,
                "user-a".into(),
                "example.test".into(),
            )
            .unwrap();
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let inputs = ScratchDir::new("undo-failed-install-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            FAIL_NEXT_UNDO_INSTALL_COPY.store(true, std::sync::atomic::Ordering::SeqCst);
            FAIL_NEXT_RESTORE_REOPEN.store(true, std::sync::atomic::Ordering::SeqCst);
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("Could not put the copy back"),
                "{}",
                error.message()
            );
            assert!(
                !error.message().contains("was put back"),
                "{}",
                error.message()
            );
            let verify = Database::open(layout.legacy_database()).unwrap();
            let names: Vec<String> = verify
                .list_profiles()
                .unwrap()
                .into_iter()
                .map(|profile| profile.full_name.clone())
                .collect();
            assert!(
                names.contains(&"Archived Holdings Inc".to_string()),
                "{names:?}"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        let scratch = ScratchDir::new("undo-failed-install-reopen");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::a_failed_undo_install_never_says_the_database_was_put_back",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .status()
            .unwrap();
        assert!(status.success(), "the failed-install/reopen child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok")
        );
    }

    /// #523: a demotion that cannot finish leaves a durable room marker, so restarting the
    /// process cannot unblock the restored queue; the failed undo's own copy is removed.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn a_failed_undo_demotion_blocks_sending_after_restart_and_removes_its_copy() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            insert_draft(
                "2551Q",
                2026,
                Some(1),
                "Queued",
                "{\"status\":\"Queued\"}",
                "2026-06-01 00:00:00",
            );
            let inputs = ScratchDir::new("undo-demote-fail-inputs");
            import_archive_from(&profile_archive(&inputs)).unwrap();
            let data = db::app_database_path().parent().unwrap().to_path_buf();
            let copy = std::fs::read_dir(&data)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("bir_data.safety-")
                })
                .expect("the import safety copy");
            let conn = rusqlite::Connection::open(&copy).unwrap();
            conn.execute_batch(
                "CREATE TRIGGER fail_undo_demotion BEFORE UPDATE ON form_drafts BEGIN SELECT RAISE(ABORT, 'demote blocked'); END;",
            ).unwrap();
            drop(conn);
            let before: Vec<_> = std::fs::read_dir(&data)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.safety-"))
                .collect();
            let error = undo_last_import(&args(vec![])).unwrap_err();
            assert!(
                error.message().contains("could not be made safe"),
                "{}",
                error.message()
            );
            let marker = data.join("bir_data.db.restored-rows-pending");
            assert!(marker.is_file(), "the durable room marker exists");
            let after: Vec<_> = std::fs::read_dir(&data)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("bir_data.safety-"))
                .collect();
            assert_eq!(
                after.len(),
                before.len(),
                "the failed undo added no way-back copy: {after:?}"
            );
            with_database(|db| {
                db.conn_for_tests()
                    .execute_batch("DROP TRIGGER fail_undo_demotion;")
                    .map_err(db_error)
            })
            .unwrap();
            crate::account_gate::set_unlocked(true);
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let handle = open_database_slot().unwrap();
            start_submission_worker(handle);
            wake_submission_worker();
            std::thread::sleep(std::time::Duration::from_millis(1200));
            assert_eq!(bir_core::background_cron::token_transport_counts(), (0, 0));
            assert!(!marker.exists(), "a successful retry cleared the marker");
            bir_core::background_cron::use_token_fetching_transport(false);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_failed_undo_demotion_blocks_sending_after_restart_and_removes_its_copy",
            &ScratchDir::new("undo-demote-fail"),
        );
    }

    /// #523: undo follows the copy recorded for the newest import/undo, not the highest
    /// numeric stamp, so a backward clock cannot make an older copy win.
    #[test]
    fn undo_restores_the_recorded_copy_after_a_backward_clock_step() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let data = db::app_database_path().parent().unwrap().to_path_buf();
            for (stamp, tin, name) in [
                (20u32, "111111110", "Wrong High Stamp Corp"),
                (10u32, "222222220", "Recorded Pre Import Corp"),
            ] {
                let seed = data.join(format!("seed-{stamp}.db"));
                let db = Database::open(&seed).unwrap();
                db.create_taxpayer(new_taxpayer(tin, name)).unwrap();
                db.checkpoint().unwrap();
                drop(db);
                std::fs::copy(&seed, data.join(format!("bir_data.safety-{stamp}.db"))).unwrap();
            }
            std::fs::write(
                data.join(".bir_data.last-safety-copy"),
                "bir_data.safety-10.db\n",
            )
            .unwrap();
            undo_last_import(&args(vec![])).unwrap();
            assert!(
                profile_names().contains(&"Recorded Pre Import Corp".to_string()),
                "{:?}",
                profile_names()
            );
            assert!(
                !profile_names().contains(&"Wrong High Stamp Corp".to_string()),
                "{:?}",
                profile_names()
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "undo_restores_the_recorded_copy_after_a_backward_clock_step",
            &ScratchDir::new("undo-recorded-copy"),
        );
    }

    /// `import_archive_from` replaces the open database with a database
    /// archive, after a safety copy of the file it replaces. That path
    /// writes the app's database file and reads its key, so it runs in a
    /// child test process whose scratch device holds the room database and
    /// whose `EBIR_TEST_ENV` keeps the key off the keychain: never the live
    /// database.
    #[test]
    fn import_archive_from_restores_a_database_archive() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_IMPORT_ARCHIVE_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            restore_a_database_archive_in(std::path::Path::new(&scratch));
            return;
        }
        let scratch = ScratchDir::new("database");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::import_archive_from_restores_a_database_archive",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the database import child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran the import"
        );
    }

    /// The child's half of the test above, in the scratch environment its
    /// parent set; it refuses to run anywhere else.
    fn restore_a_database_archive_in(scratch: &std::path::Path) {
        bir_core::platform::set_device_dir_override(Some(scratch.to_path_buf()));
        let layout = bir_core::rooms::Layout::at(scratch);
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        crate::account_gate::set_unlocked(true);
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        assert_eq!(
            db::app_database_path(),
            layout.legacy_database(),
            "the scratch room database"
        );
        assert!(
            bir_core::db::test_environment(),
            "the key stays off the keychain"
        );
        with_database(|db| {
            db.create_taxpayer(new_taxpayer("123456788", "Replaced Trading Corp"))
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        write_neutral_legacy_claim_record(&layout);
        let source = Database::open(scratch.join("source.db")).unwrap();
        source
            .create_taxpayer(new_taxpayer("987654320", "Restored Holdings Inc"))
            .unwrap();
        source.checkpoint().unwrap();
        let archive = scratch.join("backup.zip");
        bir_core::export::export_database_zip(&source, &archive).unwrap();
        drop(source);

        // A folder under review for the eBIRForms import, read against the
        // database about to be replaced.
        let legacy_folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../bir-core/tests/legacy-ebirforms");
        crate::legacy_import_module::scan_folder(&legacy_folder).unwrap();
        assert!(crate::legacy_import_module::holds_scan());

        let other_archive = scratch.join("other-account-backup.zip");
        let other_source = Database::open(scratch.join("source.db")).unwrap();
        bir_core::export::export_database_zip(&other_source, &other_archive).unwrap();
        drop(other_source);
        bir_core::export::write_archive_account(
            &other_archive,
            &bir_core::export::ArchiveAccount {
                origin: "example.test".into(),
                user_id: "user-b".into(),
                practice: false,
            },
        )
        .unwrap();
        let refused = import_archive_from(&other_archive).unwrap_err();
        assert_eq!(refused.message(), RESTORE_OTHER_ACCOUNT_REFUSED);

        assert_eq!(
            to_json(&import_archive_from(&archive).unwrap()),
            serde_json::json!({ "kind": "database" })
        );
        assert!(
            !crate::legacy_import_module::holds_scan(),
            "a scan reviewed against the replaced database is still held"
        );
        let safety_copies: Vec<_> = std::fs::read_dir(open_room_folder())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("bir_data.safety-")
            })
            .collect();
        assert_eq!(safety_copies.len(), 1, "a safety copy of the replaced file");
        // The safety copy holds the just-created taxpayer because the import
        // checkpoints the WAL before copying — a raw copy alone can leave
        // committed data still in -wal, out of the file it saved.
        let safety_copy = Database::open(&safety_copies[0]).unwrap();
        assert!(
            safety_copy
                .list_profiles()
                .unwrap()
                .iter()
                .any(|profile| profile.full_name == "Replaced Trading Corp"),
            "the safety copy missed the committed profile"
        );
        drop(safety_copy);
        let tins = with_database(|db| {
            Ok(db
                .list_profiles()
                .map_err(db_error)?
                .iter()
                .map(|profile| profile.tin.full())
                .collect::<Vec<_>>())
        })
        .unwrap();
        assert_eq!(tins, [ARCHIVE_TIN], "the archive's database is open");
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// Run the test `name` again in a child process whose database is
    /// `<scratch>/data/bir_data.db` and whose `EBIR_TEST_ENV` keeps the key off
    /// the keychain: a database import writes the app's database file, so it
    /// never runs against this process's. The child writes `child-done`.
    fn run_in_scratch_process(name: &str, scratch: &ScratchDir) {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("bir_module::tests::{name}"),
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(IMPORT_CHILD, scratch.path())
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "{name}: the child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "{name}: the child ran to its end"
        );
    }

    const IMPORT_CHILD: &str = "BIR_IMPORT_ARCHIVE_CHILD_SCRATCH";

    /// The child's start: its scratch folder, after the checks that it runs
    /// on a scratch database and never the live one.
    fn import_child(scratch: &std::ffi::OsStr) -> std::path::PathBuf {
        let scratch = std::path::PathBuf::from(scratch);
        std::fs::create_dir_all(scratch.join("inputs")).unwrap();
        bir_core::platform::set_device_dir_override(Some(scratch.clone()));
        let layout = bir_core::rooms::Layout::at(&scratch);
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        crate::account_gate::set_unlocked(true);
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        assert_eq!(
            db::app_database_path(),
            layout.legacy_database(),
            "the scratch room database"
        );
        assert!(
            db::app_database_path().starts_with(&scratch),
            "the scratch room database is inside the scratch folder"
        );
        assert!(
            bir_core::db::test_environment(),
            "the key stays off the keychain"
        );
        with_database(|db| {
            db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        write_neutral_legacy_claim_record(&layout);
        scratch
    }

    /// Ordinary restore fixtures carry a completed claim record that matches no archive: with no
    /// positive legacy-backup proof missing, the content rule below is what the test exercises.
    pub(super) fn write_neutral_legacy_claim_record(layout: &bir_core::rooms::Layout) {
        write_legacy_claim_record(layout, legacy_claim_record("not-user-a", None, None));
    }

    fn legacy_claim_record(
        user_id: &str,
        raw_sha256: Option<String>,
        zip_sha256: Option<String>,
    ) -> bir_core::legacy_claim::Record {
        bir_core::legacy_claim::Record {
            stamp: "stamp".into(),
            room: None,
            origin: Some("example.test".into()),
            user_id: Some(user_id.into()),
            email: None,
            unlocked_by: Some(bir_core::legacy_claim::UnlockedBy::NoLock),
            os_login_used: false,
            raw_user_version: None,
            raw_sha256,
            zip: Some("bir_data.pre-rooms-test-deadbeef.zip".into()),
            zip_sha256,
            copy_proof: None,
            legacy_aside_file: None,
            hash_checked: false,
            open_checked: false,
            step: bir_core::legacy_claim::Step::Done,
            failure: None,
            done_at: Some("2026-12-01T00:00:00+00:00".into()),
            launch_days: Vec::new(),
            room_opened_since: false,
            zip_deleted_at: None,
            legacy_file: None,
            owner_pin_phc: None,
        }
    }

    fn write_legacy_claim_record(
        layout: &bir_core::rooms::Layout,
        record: bir_core::legacy_claim::Record,
    ) {
        let store = bir_core::rooms::DeviceStore::open(layout).unwrap();
        drop(store);
        let conn = rusqlite::Connection::open(layout.device_db()).unwrap();
        conn.execute(
            "INSERT INTO migration (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![
                bir_core::legacy_claim::RECORD_KEY,
                serde_json::to_string(&record).unwrap()
            ],
        )
        .unwrap();
    }

    /// A database backup archive of a database holding "Restored Holdings Inc".
    fn good_database_archive(scratch: &std::path::Path) -> std::path::PathBuf {
        let source = Database::open(scratch.join("inputs").join("source.db")).unwrap();
        source
            .create_taxpayer(new_taxpayer("987654320", "Restored Holdings Inc"))
            .unwrap();
        source.checkpoint().unwrap();
        let archive = scratch.join("inputs").join("good.zip");
        bir_core::export::export_database_zip(&source, &archive).unwrap();
        drop(source);
        archive
    }

    /// The names of the profiles in the open database.
    fn profile_names() -> Vec<String> {
        with_database(|db| {
            Ok(db
                .list_profiles()
                .map_err(db_error)?
                .into_iter()
                .map(|profile| profile.full_name.clone())
                .collect())
        })
        .unwrap()
    }

    /// The folder holding the open room's database.
    fn open_room_folder() -> std::path::PathBuf {
        db::app_database_path()
            .parent()
            .expect("the room database has a folder")
            .to_path_buf()
    }

    /// Files next to the database that an import must not leave behind or
    /// make before it is sure: safety copies and staging files.
    fn import_leftovers(_scratch: &std::path::Path) -> Vec<String> {
        let Some(folder) = db::app_database_path()
            .parent()
            .map(|path| path.to_path_buf())
        else {
            return Vec::new();
        };
        std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| {
                        name.starts_with("bir_data.safety-") || name.contains(".import-")
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The restore pause must not overwrite a sign-out that happened while the
    /// import held it: dropping the guard asks the session machine for the
    /// pause truth instead of restoring the boolean it captured.
    #[test]
    fn restore_unpause_rederives_the_pause_after_a_sign_out() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        crate::open_room::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        crate::account_gate::set_unlocked(true);
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        crate::session::sync_pause();
        assert!(!bir_core::background_cron::submission_paused());
        let restore_pause = UnpauseOnDrop::new();
        assert!(bir_core::background_cron::submission_paused());
        crate::account_gate::force_locked(crate::session::sign_out);
        assert!(
            bir_core::background_cron::submission_paused(),
            "phase after sign-out: {:?}",
            crate::session::snapshot().phase_kind
        );
        drop(restore_pause);
        assert!(
            bir_core::background_cron::submission_paused(),
            "the sign-out's pause survives the restore guard's drop"
        );
        crate::session::reset_for_tests();
        crate::open_room::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        bir_core::platform::set_device_dir_override(None);
        crate::account_gate::set_unlocked(false);
    }

    /// With no open room, a database restore fails closed instead of replacing
    /// whatever the default path names.
    #[test]
    fn a_database_restore_without_an_open_room_fails_closed() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        crate::open_room::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        let scratch = tempfile::tempdir().unwrap();
        let default_path = scratch.path().join("owned-default.db");
        bir_core::db::set_database_path_override(Some(default_path.clone()));
        {
            let default_db = Database::open(&default_path).unwrap();
            default_db.checkpoint().unwrap();
        }
        let before = std::fs::read(&default_path).unwrap();
        std::fs::create_dir_all(scratch.path().join("inputs")).unwrap();
        let archive = good_database_archive(scratch.path());
        let error = restore_database_archive(&archive, 97).expect_err("no room is open");
        assert!(
            error.message().contains("no room is open"),
            "{}",
            error.message()
        );
        assert_eq!(
            std::fs::read(&default_path).unwrap(),
            before,
            "the default database is byte-identical"
        );
        bir_core::db::set_database_path_override(None);
        crate::session::reset_for_tests();
        crate::open_room::reset_for_tests();
    }

    /// An archive whose database cannot replace the live one is refused
    /// before anything changes: the open database keeps its data and
    /// connection, no safety copy is made, no staging file is left.
    #[test]
    fn a_database_archive_that_fails_its_checks_changes_nothing() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = scratch.join("inputs").join("bad.zip");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            zip.start_file("bir_data.db", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, &b"\x01\x02not-sqlite-".repeat(512)).unwrap();
            zip.finish().unwrap();

            match import_archive_from(&archive) {
                Ok(_) => panic!("an archive that is not a database was imported"),
                Err(error) => {
                    assert!(
                        error.message().contains("not a plain SQLite"),
                        "{}",
                        error.message()
                    );
                    assert!(error.message().contains("left as it is"));
                }
            }
            assert_eq!(import_leftovers(&scratch), Vec::<String>::new());
            assert!(!RELEASED.get(), "the live connection was never let go");
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_database_archive_that_fails_its_checks_changes_nothing",
            &ScratchDir::new("unfit"),
        );
    }

    /// #527 box 13: a pre-rooms safety zip is the claiming account's backup, never a device-wide
    /// backup. A record naming another account refuses the real restore verb before anything is
    /// staged; the same zip with its own account's record restores (the positive control).
    #[test]
    fn a_pre_rooms_backup_restores_only_for_the_account_it_belongs_to() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let good = good_database_archive(&scratch);
            let original_name = scratch
                .join("inputs")
                .join("bir_data.pre-rooms-test-deadbeef.zip");
            std::fs::copy(&good, &original_name).unwrap();
            let archive = scratch.join("inputs").join("renamed-backup.zip");
            std::fs::copy(&original_name, &archive).unwrap();
            let layout = bir_core::rooms::Layout::at(&scratch);
            let archive_hash = pre_rooms_archive_sha256(&archive).unwrap();
            let archive_entry_hash = bir_core::legacy_claim::zip_entry_sha256(&archive).unwrap();
            let write_record = |user_id: &str, zip_sha256: Option<String>| {
                write_legacy_claim_record(
                    &layout,
                    legacy_claim_record(user_id, Some(archive_entry_hash.clone()), zip_sha256),
                );
            };

            write_record("user-b", Some(archive_hash.clone()));
            let error = restore_database_archive(&archive, 41)
                .expect_err("another account restored the pre-rooms backup");
            assert!(
                error.message().contains("belongs to another account"),
                "{}",
                error.message()
            );
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            write_record("user-a", Some("00".repeat(32)));
            let error = restore_database_archive(&archive, 42)
                .expect_err("a different zip under the recorded name restored");
            assert!(
                error.message().contains("belongs to another account"),
                "{}",
                error.message()
            );
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            write_record("user-a", Some(archive_hash));
            restore_database_archive(&archive, 43).expect("the owning account restores");
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_pre_rooms_backup_restores_only_for_the_account_it_belongs_to",
            &ScratchDir::new("pre-rooms-owner"),
        );
    }

    fn assert_restore_refused_without_claim_proof(scratch: &std::path::Path) {
        let archive = good_database_archive(scratch);
        let error = restore_database_archive(&archive, 44)
            .expect_err("a restore without positive claim proof was allowed");
        assert!(
            error
                .message()
                .contains("cannot prove the account it belongs to"),
            "{}",
            error.message()
        );
        assert_eq!(profile_names(), ["Kept Trading Corp"]);
    }

    #[test]
    fn pre_rooms_restore_fails_closed_without_the_device_database() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            std::fs::remove_file(scratch.join("device.db")).unwrap();
            assert_restore_refused_without_claim_proof(&scratch);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "pre_rooms_restore_fails_closed_without_the_device_database",
            &ScratchDir::new("pre-rooms-no-device-db"),
        );
    }

    #[test]
    fn pre_rooms_restore_fails_closed_when_the_claim_store_is_unreadable() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            std::fs::write(scratch.join("device.db"), b"not a sqlite database").unwrap();
            assert_restore_refused_without_claim_proof(&scratch);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "pre_rooms_restore_fails_closed_when_the_claim_store_is_unreadable",
            &ScratchDir::new("pre-rooms-unreadable-claim"),
        );
    }

    #[test]
    fn pre_rooms_restore_fails_closed_without_a_claim_record() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let conn = rusqlite::Connection::open(scratch.join("device.db")).unwrap();
            conn.execute(
                "DELETE FROM migration WHERE key = ?1",
                rusqlite::params![bir_core::legacy_claim::RECORD_KEY],
            )
            .unwrap();
            drop(conn);
            assert_restore_refused_without_claim_proof(&scratch);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "pre_rooms_restore_fails_closed_without_a_claim_record",
            &ScratchDir::new("pre-rooms-no-claim-record"),
        );
    }

    /// R1: a send whose job key lands after the first active-jobs check is still seen before the
    /// swap. The first import is refused; with the send finished the same archive imports — the
    /// positive control that the refusal really is the registered send.
    #[test]
    fn r1_a_send_registering_before_the_import_swap_is_seen() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            let key = bir_core::background_cron::room_job_key(
                &crate::open_room::job_key_prefix(),
                "job:import-race",
            );
            {
                let key = key.clone();
                AFTER_ACTIVE_JOBS_CHECK.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        bir_core::background_cron::get_active_jobs()
                            .lock()
                            .unwrap()
                            .insert(key);
                    }));
                });
            }
            match restore_database_archive(&archive, 31) {
                Ok(_) => panic!("the import swapped under a send that registered after the check"),
                Err(error) => assert!(
                    error.message().contains("A return is being sent"),
                    "{}",
                    error.message()
                ),
            }
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .remove(&key);
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            restore_database_archive(&archive, 32).expect("the positive control imports");
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "r1_a_send_registering_before_the_import_swap_is_seen",
            &ScratchDir::new("import-race"),
        );
    }

    /// #527 box 24: a room close while a database import is still only staged ends the import.
    /// Nothing is installed; after the room is opened again the same archive is the positive control.
    #[test]
    fn a_close_during_a_database_import_installs_nothing() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            AFTER_RESTORE_CHECKPOINT.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(|| {
                    crate::session::close(crate::session::Reason::SignOut);
                }));
            });
            match restore_database_archive(&archive, 41) {
                Ok(_) => panic!("the import installed after its room closed"),
                Err(error) => assert!(
                    error.message().contains("room closed during the import"),
                    "{}",
                    error.message()
                ),
            }
            crate::account_gate::set_unlocked(true);
            let layout = bir_core::rooms::Layout::at(&scratch);
            crate::session::open_legacy_in_place_for_test(
                &layout,
                "user-a".into(),
                "example.test".into(),
            )
            .unwrap();
            assert_eq!(
                profile_names(),
                ["Kept Trading Corp"],
                "the closed import changed the room it left"
            );
            restore_database_archive(&archive, 42).expect("the positive control imports");
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_close_during_a_database_import_installs_nothing",
            &ScratchDir::new("import-close"),
        );
    }

    /// No safety copy, no import: when the copy of the file about to be
    /// replaced cannot be made, the import stops with that said, the live
    /// database keeps its data, and nothing is left behind.
    #[test]
    fn a_failed_safety_copy_stops_the_database_import() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            FAIL_NEXT_SAFETY_COPY.store(true, std::sync::atomic::Ordering::SeqCst);
            match restore_database_archive(&archive, 7) {
                Ok(_) => panic!("the import went on without a safety copy"),
                Err(error) => {
                    assert!(
                        error.message().contains("safety copy"),
                        "{}",
                        error.message()
                    );
                    assert!(error.message().contains("nothing was imported"));
                }
            }
            assert_eq!(
                import_leftovers(&scratch),
                Vec::<String>::new(),
                "the failed copy leaves nothing behind"
            );
            assert!(!RELEASED.get(), "the live connection was never let go");
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_failed_safety_copy_stops_the_database_import",
            &ScratchDir::new("safety"),
        );
    }

    /// A checkpoint that another connection's read snapshot holds back is an
    /// error, and the import stops on it: no safety copy, the connection is
    /// never let go, the live database keeps its latest commit and no file
    /// beside it (the -wal holding that commit, the -shm) was deleted.
    /// (Before, the busy answer was ignored: the safety copy missed the
    /// commit still in the -wal, and the install deleted the -wal.)
    #[test]
    fn a_checkpoint_a_reader_holds_back_stops_the_database_import() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            let db_path = db::app_database_path();
            let reader = Database::open_existing_read_only(&db_path).unwrap();
            reader.conn_for_tests().execute_batch("BEGIN").unwrap();
            let _: i64 = reader
                .conn_for_tests()
                .query_row("SELECT count(*) FROM profiles", [], |row| row.get(0))
                .unwrap();
            with_database(|db| {
                db.create_taxpayer(new_taxpayer("111222333", "Latest Commit Corp"))
                    .map_err(db_error)?;
                Ok(())
            })
            .unwrap();
            let files = || {
                let mut names: Vec<String> = std::fs::read_dir(open_room_folder())
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                names
            };
            let before = files();
            assert!(
                before.contains(&"bir_data.db-wal".to_string()),
                "{before:?}"
            );

            match restore_database_archive(&archive, 11) {
                Ok(_) => panic!("the import went on over a checkpoint that did not finish"),
                Err(error) => {
                    assert!(
                        error.message().contains("in use elsewhere"),
                        "{}",
                        error.message()
                    );
                    assert!(error.message().contains("nothing was imported"));
                    // Words for a person: no error kind, no page counts.
                    assert!(
                        !error.message().contains("Other error"),
                        "{}",
                        error.message()
                    );
                    assert!(
                        !error.message().contains("log pages"),
                        "{}",
                        error.message()
                    );
                }
            }
            assert_eq!(files(), before, "no file made, none deleted");
            assert_eq!(import_leftovers(&scratch), Vec::<String>::new());
            assert!(!RELEASED.get(), "the live connection was never let go");
            assert_eq!(profile_names(), ["Kept Trading Corp", "Latest Commit Corp"]);

            // The reader done, the same import goes through.
            reader.conn_for_tests().execute_batch("COMMIT").unwrap();
            drop(reader);
            restore_database_archive(&archive, 12).expect("nothing holds the log now");
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_checkpoint_a_reader_holds_back_stops_the_database_import",
            &ScratchDir::new("busy"),
        );
    }

    /// The safety copy holds every commit: one lock is held from the
    /// checkpoint to the swap, so a writer on the shared connection (as the
    /// submission worker is) that tries to commit between the checkpoint and
    /// the copy waits, or its commit is in the copy. (Before, the lock was let
    /// go after the checkpoint: such a commit went to the -wal only, after the
    /// checkpoint, and the copy missed it.)
    #[test]
    fn a_commit_between_the_checkpoint_and_the_safety_copy_waits_or_is_copied() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            let handle = open_database_slot().unwrap();
            let committed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let seen_before_copy = std::rc::Rc::new(std::cell::Cell::new(None));
            let writer = std::rc::Rc::new(std::cell::RefCell::new(None));
            {
                let committed = committed.clone();
                let seen_before_copy = seen_before_copy.clone();
                let writer = writer.clone();
                AFTER_RESTORE_CHECKPOINT.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        let flag = committed.clone();
                        *writer.borrow_mut() = Some(std::thread::spawn(move || {
                            let db = bir_core::lock_timing::lock(&handle).unwrap();
                            db.create_taxpayer(new_taxpayer("111222333", "Gap Writer Corp"))
                                .unwrap();
                            flag.store(true, std::sync::atomic::Ordering::SeqCst);
                        }));
                        // Give the writer every chance to commit before the copy.
                        let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
                        while !committed.load(std::sync::atomic::Ordering::SeqCst)
                            && std::time::Instant::now() < until
                        {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        seen_before_copy
                            .set(Some(committed.load(std::sync::atomic::Ordering::SeqCst)));
                    }));
                });
            }

            restore_database_archive(&archive, 21).expect("the import");
            let writer = writer.borrow_mut().take().expect("the hook ran");
            writer.join().expect("the writer committed after the swap");
            let committed_before_copy = seen_before_copy.get().expect("the hook ran");

            let copy = Database::open(open_room_folder().join("bir_data.safety-21.db")).unwrap();
            let in_copy = copy
                .list_profiles()
                .unwrap()
                .iter()
                .any(|profile| profile.full_name == "Gap Writer Corp");
            assert!(
                !committed_before_copy || in_copy,
                "a commit made before the copy is missing from it"
            );
            assert!(!committed_before_copy, "the writer waited for the lock");
            assert!(
                copy.list_profiles()
                    .unwrap()
                    .iter()
                    .any(|profile| profile.full_name == "Kept Trading Corp")
            );
            drop(copy);
            assert_eq!(profile_names(), ["Restored Holdings Inc"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_commit_between_the_checkpoint_and_the_safety_copy_waits_or_is_copied",
            &ScratchDir::new("gap"),
        );
    }

    /// The shared restored-queue case: month 5 is either unclaimed or claimed
    /// but never started with an expired lease; month 6 is claimed after its
    /// PUT started. Both must survive the worker tick without a transport call.
    fn restored_queued_rows_case(
        test_name: &'static str,
        scratch_dir: &'static str,
        month_five_claimed_unstarted: bool,
    ) {
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let source = Database::open(scratch.join("inputs").join("queued-source.db")).unwrap();
            source
                .create_taxpayer(new_taxpayer("987654320", "Restored Holdings Inc"))
                .unwrap();
            let profile = source.get_profile(ARCHIVE_TIN).unwrap().unwrap();
            for month in [5, 6] {
                let mut queued = bir_core::forms::form_1601c::Form1601CDraft::new_from_profile(
                    &profile, 2024, month,
                );
                queued.any_taxes_withheld = false;
                queued
                    .transition_to_queued()
                    .expect("a valid queued return");
                if month == 5 && month_five_claimed_unstarted {
                    queued.submission_claim_token = Some("restore-expired-claim-token".into());
                    queued.submission_claimed_at = Some("2024-05-01T00:00:00Z".into());
                    queued.submission_claim_lease_until = Some("2024-05-01T00:10:00Z".into());
                    queued.submission_error = Some(
                        "Submission outcome pending. Automatic retry is disabled unless the claim lease expires before PUT starts; keep any BIR confirmation or receipt and contact support for manual reconciliation before taking another submission action."
                            .into(),
                    );
                }
                if month == 6 {
                    queued.submission_claim_token = Some("restore-claim-token".into());
                    queued.submission_claimed_at = Some("2024-06-01T00:00:00Z".into());
                    queued.submission_claim_lease_until = Some("2024-06-01T00:10:00Z".into());
                    queued.submission_put_started_at = Some("2024-06-01T00:01:00Z".into());
                    queued.submission_error = Some(
                        "Submission outcome pending. Automatic retry is disabled unless the claim lease expires before PUT starts; keep any BIR confirmation or receipt and contact support for manual reconciliation before taking another submission action."
                            .into(),
                    );
                }
                source.save_queued_1601c_draft(&queued).unwrap();
            }
            source.checkpoint().unwrap();
            let claimed_in_backup: (String, String, Option<String>) = source
                .conn_for_tests()
                .query_row(
                    "SELECT status, data_json, updated_at FROM form_drafts
                     WHERE form_code = '1601C' AND taxable_year = 2024 AND quarter = 6",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
            let archive = scratch.join("inputs").join("queued.zip");
            bir_core::export::export_database_zip(&source, &archive).unwrap();
            drop(source);

            bir_core::background_cron::set_submission_paused(false);
            restore_database_archive(&archive, 96).expect("the restore");
            assert!(
                !bir_core::background_cron::submission_paused(),
                "the restore lifted its pause"
            );
            let handle = open_database_slot().unwrap();
            let read_rows = |db: &Database| {
                db.conn_for_tests()
                    .prepare(
                        "SELECT quarter, status, data_json, updated_at FROM form_drafts
                         WHERE form_code = '1601C' AND taxable_year = 2024 AND quarter IN (5, 6)
                         ORDER BY quarter",
                    )
                    .unwrap()
                    .query_map([], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                    })
                    .unwrap()
                    .collect::<Result<Vec<(i64, String, String, Option<String>)>, _>>()
                    .unwrap()
            };
            let before = {
                let db = handle.lock().unwrap();
                let rows = read_rows(&db);
                assert_eq!(rows.len(), 2, "{rows:?}");
                assert_eq!(rows[0].0, 5);
                let month_five: serde_json::Value = serde_json::from_str(&rows[0].2).unwrap();
                if month_five_claimed_unstarted {
                    assert_eq!(rows[0].1, "Queued", "{month_five:?}");
                    assert_eq!(month_five["restored_send_hold"], true);
                    assert_eq!(
                        month_five["submission_claim_token"],
                        "restore-expired-claim-token"
                    );
                } else {
                    assert_eq!(rows[0].1, "Draft");
                    assert!(
                        rows[0].2.contains("came from a database restore"),
                        "{rows:?}"
                    );
                }
                assert_eq!(rows[1].1, claimed_in_backup.0);
                assert_eq!(rows[1].3, claimed_in_backup.2);
                let backup_json: serde_json::Value =
                    serde_json::from_str(&claimed_in_backup.1).unwrap();
                let started_json: serde_json::Value = serde_json::from_str(&rows[1].2).unwrap();
                for key in [
                    "submission_claim_token",
                    "submission_claimed_at",
                    "submission_put_started_at",
                    "relay_pending",
                    "submission_error",
                ] {
                    assert_eq!(started_json[key], backup_json[key], "{key}");
                }
                assert_eq!(started_json["restored_send_hold"], true);
                assert_ne!(
                    started_json["submission_claim_lease_until"],
                    backup_json["submission_claim_lease_until"],
                    "the restored backup lease does not pin the row into the future"
                );
                if !month_five_claimed_unstarted {
                    let unstarted_id: i64 = db
                        .conn_for_tests()
                        .query_row(
                            "SELECT id FROM form_drafts
                             WHERE form_code = '1601C' AND taxable_year = 2024 AND quarter = 5",
                            [],
                            |row| row.get(0),
                        )
                        .unwrap();
                    let send = crate::send_state::stored_send(&db, unstarted_id).unwrap();
                    assert_eq!(send["stage"], "refused");
                    assert!(
                        send["line"]
                            .as_str()
                            .is_some_and(|line| line.contains("came from a database restore")),
                        "{send:?}"
                    );
                }
                rows
            };
            bir_core::background_cron::reset_network_transport_counts();
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(bir_core::background_cron::run_queue_tick(handle.clone()));
            assert_eq!(
                bir_core::background_cron::network_transport_counts(),
                (0, 0),
                "neither restored row opened or used a transport"
            );
            let after = {
                let db = handle.lock().unwrap();
                read_rows(&db)
            };
            assert_eq!(after, before, "the worker did not send or alter either row");
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(test_name, &ScratchDir::new(scratch_dir));
    }

    /// A whole-database restore is never a send: its unclaimed Queued rows come
    /// back in the existing refused/"Not sent" state, so lifting the restore
    /// pause and running the worker sends nothing.
    #[test]
    fn a_restored_queued_row_is_not_sent_after_the_pause_lifts() {
        if crate::test_isolation::isolate() {
            return;
        }
        restored_queued_rows_case(
            "a_restored_queued_row_is_not_sent_after_the_pause_lifts",
            "restore-queued",
            false,
        );
    }

    /// A restored claimed row whose PUT never started is restore-held too: the
    /// backup lease is expired at restore, and the worker reconciles but never sends it.
    #[test]
    fn a_restored_claimed_unstarted_queued_row_is_not_sent() {
        if crate::test_isolation::isolate() {
            return;
        }
        restored_queued_rows_case(
            "a_restored_claimed_unstarted_queued_row_is_not_sent",
            "restore-claimed-unstarted",
            true,
        );
    }

    /// A3a/D2: a successful install whose fresh room reopen fails still cannot leave the room's
    /// handle on the placeholder. The live restored file is opened back into that handle, so the
    /// next read sees the restored data.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn a_failed_reopen_reopens_the_restored_file_in_the_rooms_handle() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            bir_core::test_env::with_var("BIR_DATABASE_PATH", None::<&str>, || {
                let _turn = crate::session::test_turn();
                let scratch = std::path::PathBuf::from(scratch);
                bir_core::platform::set_device_dir_override(Some(scratch.clone()));
                let layout = bir_core::rooms::Layout::at(&scratch);
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                std::fs::create_dir_all(scratch.join("inputs")).unwrap();
                crate::account_gate::set_unlocked(true);
                crate::session::open_legacy_in_place_for_test(
                    &layout,
                    "user-a".into(),
                    "example.test".into(),
                )
                .unwrap();
                with_database(|db| {
                    db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                        .map_err(db_error)?;
                    Ok(())
                })
                .unwrap();
                write_neutral_legacy_claim_record(&layout);
                let archive = good_database_archive(&scratch);
                // Even a single-room name on this thread must not split the import: the open room is
                // the database slot, so it is the file the archive replaces.
                db::set_database_path_override(Some(scratch.join("named").join("bir_data.db")));
                FAIL_NEXT_RESTORE_REOPEN.store(true, std::sync::atomic::Ordering::SeqCst);

                restore_database_archive(&archive, 92).expect("the install itself succeeded");
                db::set_database_path_override(None);
                assert_eq!(profile_names(), ["Restored Holdings Inc"]);
                std::fs::write(scratch.join("child-done"), "ok").unwrap();
            });
            return;
        }
        run_in_scratch_process(
            "a_failed_reopen_reopens_the_restored_file_in_the_rooms_handle",
            &ScratchDir::new("reopen-in-place"),
        );
    }

    /// #799/C: if the fresh reopen and the in-place recovery both fail, the placeholder is
    /// never served again: the machine blocks the room and database access refuses. A child
    /// process: SESSION, the account file's folder and the thread's database slot are process-wide.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn a_double_reopen_failure_makes_the_room_unavailable() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            bir_core::test_env::with_var("BIR_DATABASE_PATH", None::<&str>, || {
                let _turn = crate::session::test_turn();
                let scratch = std::path::PathBuf::from(scratch);
                std::fs::create_dir_all(scratch.join("inputs")).unwrap();
                bir_core::platform::set_device_dir_override(Some(scratch.clone()));
                let layout = bir_core::rooms::Layout::at(&scratch);
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                crate::account_gate::set_unlocked(true);
                crate::session::open_legacy_in_place_for_test(
                    &layout,
                    "user-a".into(),
                    "example.test".into(),
                )
                .unwrap();
                with_database(|db| {
                    db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                        .map_err(db_error)?;
                    Ok(())
                })
                .unwrap();
                write_neutral_legacy_claim_record(&layout);
                let archive = good_database_archive(&scratch);
                FAIL_NEXT_RESTORE_REOPEN.store(true, std::sync::atomic::Ordering::SeqCst);
                FAIL_NEXT_RESTORE_IN_PLACE.store(true, std::sync::atomic::Ordering::SeqCst);

                let error = restore_database_archive(&archive, 93)
                    .expect_err("the double failure is reported");
                assert!(
                    error.message().contains("recovery also failed"),
                    "{}",
                    error.message()
                );
                let slot_error = match open_database_slot() {
                    Err(error) => error,
                    Ok(_) => panic!("the room still serves the in-memory placeholder"),
                };
                assert!(
                    slot_error.message().contains("no room is open"),
                    "{}",
                    slot_error.message()
                );
                assert_eq!(
                    crate::session::snapshot().phase_kind,
                    crate::session::PhaseKind::Blocked
                );
                assert!(!crate::account_gate::unlocked_flag());
                std::fs::write(scratch.join("child-done"), "ok").unwrap();
            });
            return;
        }
        run_in_scratch_process(
            "a_double_reopen_failure_makes_the_room_unavailable",
            &ScratchDir::new("double-reopen"),
        );
    }

    /// #799/C: the install-failure arm is fail-closed too. When putting the room's own handle
    /// back on its file also fails, a save never reaches the in-memory placeholder.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn an_install_and_reopen_failure_blocks_the_room() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            bir_core::test_env::with_var_scoped("BIR_DATABASE_PATH", None::<&str>, || {
                let _turn = crate::session::test_turn();
                let scratch = std::path::PathBuf::from(scratch);
                std::fs::create_dir_all(scratch.join("inputs")).unwrap();
                bir_core::platform::set_device_dir_override(Some(scratch.clone()));
                let layout = bir_core::rooms::Layout::at(&scratch);
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                crate::account_gate::set_unlocked(true);
                let origin = bir_core::rooms::room_origin("https://buwiz.example.test").unwrap();
                let claimant = bir_core::legacy_claim::Claimant {
                    server_url: "https://buwiz.example.test".into(),
                    user_id: "user-a".into(),
                    email: Some("user-a@example.test".into()),
                    practice: false,
                };
                let _ = bir_core::legacy_claim::LegacyClaim::at(layout.clone())
                    .expect("scratch device store")
                    .start(&claimant);
                let room_id = bir_core::rooms::room_id_for(&origin, "user-a");
                crate::session::open_room_in_place_for_test(
                    &layout,
                    room_id,
                    "user-a".into(),
                    origin,
                )
                .unwrap();
                with_database(|db| {
                    db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                        .map_err(db_error)?;
                    Ok(())
                })
                .unwrap();
                write_neutral_legacy_claim_record(&layout);
                let archive = good_database_archive(&scratch);
                FAIL_NEXT_RESTORE_INSTALL.store(true, std::sync::atomic::Ordering::SeqCst);
                FAIL_NEXT_RESTORE_IN_PLACE.store(true, std::sync::atomic::Ordering::SeqCst);

                let error = restore_database_archive(&archive, 94)
                    .expect_err("the install and recovery failures are reported");
                assert!(
                    error
                        .message()
                        .contains("the open room could not be put back on its database"),
                    "{}",
                    error.message()
                );
                let save_error = with_database(|db| {
                    db.create_taxpayer(new_taxpayer("222222222", "Memory Only Corp"))
                        .map_err(db_error)?;
                    Ok(())
                })
                .expect_err("a save must not reach the in-memory placeholder");
                assert!(
                    save_error.message().contains("no room is open"),
                    "{}",
                    save_error.message()
                );
                assert_eq!(
                    crate::session::snapshot().phase_kind,
                    crate::session::PhaseKind::Blocked
                );
                crate::session::assert_invariants();
                std::fs::write(scratch.join("child-done"), "ok").unwrap();
            });
            return;
        }
        run_in_scratch_process(
            "an_install_and_reopen_failure_blocks_the_room",
            &ScratchDir::new("install-reopen-blocked"),
        );
    }

    /// A3a/D2: in rooms mode the session's room handle is the slot. A failed install must put
    /// that same handle back on the live file at once — not leave the in-memory placeholder
    /// the swap installed — so the next read still sees the room's data.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn a_failed_install_reopens_the_rooms_live_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::session::test_turn();
        crate::open_room::reset_for_tests();
        crate::session::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        std::fs::create_dir_all(folder.path().join("inputs")).unwrap();
        crate::account_gate::set_unlocked(true);
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        with_database(|db| {
            db.create_taxpayer(new_taxpayer("123456788", "Kept Trading Corp"))
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        let archive = good_database_archive(folder.path());
        let db_path = layout.legacy_database();
        let staged = bir_core::import::stage_database_zip(&archive, &db_path).unwrap();
        std::fs::remove_file(staged.path()).unwrap();

        assert!(restore_staged_database(staged, &db_path, 91).is_err());
        assert_eq!(profile_names(), ["Kept Trading Corp"]);

        crate::session::reset_for_tests();
        crate::open_room::reset_for_tests();
        bir_core::db::set_open_room_database(None);
        bir_core::platform::set_device_dir_override(None);
        crate::account_gate::set_unlocked(false);
    }

    /// Plain build: the replace fails after the room handle was moved to the
    /// placeholder (the checked file is gone, so the rename has nothing to
    /// move). The import reports it and the room is back on the file that is
    /// still there, at once and not at the next call, with its data.
    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn a_database_replace_that_fails_puts_the_connection_back() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            let archive = good_database_archive(&scratch);
            let db_path = db::app_database_path();
            let staged = bir_core::import::stage_database_zip(&archive, &db_path).unwrap();
            std::fs::remove_file(staged.path()).unwrap();

            assert!(restore_staged_database(staged, &db_path, 9).is_err());
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            assert!(
                import_leftovers(&scratch).is_empty(),
                "a failed restore does not leave the copy it created"
            );
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_database_replace_that_fails_puts_the_connection_back",
            &ScratchDir::new("replace"),
        );
    }

    // ---------- the submission worker ----------

    /// The shell's launch starts the submission worker on the database it
    /// opens, so a queued return is sent without another GUI process or
    /// `bir` running. Opening the database reads its key, so this
    /// runs in a child test process on a scratch room database with
    /// `EBIR_TEST_ENV` (key off the keychain) and `BIR_SFTP_DRY_RUN`: never
    /// the live database, never BIR.
    #[test]
    fn the_shell_launch_starts_the_submission_worker() {
        if crate::test_isolation::isolate() {
            return;
        }
        const SCRATCH: &str = "BIR_SHELL_SUBMISSION_WORKER_SCRATCH";
        if let Some(scratch) = std::env::var_os(SCRATCH) {
            start_the_submission_worker_in(std::path::Path::new(&scratch));
            return;
        }
        let scratch = ScratchDir::new("worker");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bir_module::tests::the_shell_launch_starts_the_submission_worker",
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(SCRATCH, scratch.path())
            .env_remove("BIR_DATABASE_PATH")
            .env_remove("BIR_DEVICE_DIR")
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .status()
            .unwrap();
        assert!(status.success(), "the submission worker child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "the child ran the launch"
        );
    }

    /// The host's refusal holds where the worker starts, not only by the name
    /// of the host function the NSH door refuses: with the latch set, the
    /// launch and a sign-in's "session opened" (through the module, as the
    /// page calls it) open the database and start no worker. A child process:
    /// the latch and the worker are once per process.
    #[test]
    fn a_refused_worker_is_started_by_no_route() {
        if crate::test_isolation::isolate() {
            return;
        }
        if let Some(scratch) = std::env::var_os(IMPORT_CHILD) {
            let scratch = import_child(&scratch);
            assert!(!submission_worker_refused());
            refuse_submission_worker();
            assert!(submission_worker_refused());

            open_database_at_launch();
            assert!(!submission_worker_started(), "the launch");
            module()
                .call(
                    "cloud_account_session_opened",
                    &gpui_shell::HostArguments::new([]),
                )
                .expect("the session opens");
            assert!(!submission_worker_started(), "a sign-in's session opened");
            open_database_at_launch();
            assert!(!submission_worker_started(), "a second launch");
            // The database itself opens as before.
            assert_eq!(profile_names(), ["Kept Trading Corp"]);
            std::fs::write(scratch.join("child-done"), "ok").unwrap();
            return;
        }
        run_in_scratch_process(
            "a_refused_worker_is_started_by_no_route",
            &ScratchDir::new("refused"),
        );
    }

    /// The child's half of the test above. A profile with the test
    /// notification on makes every worker tick record a heartbeat alert, so
    /// the alert appearing proves the worker runs on the shell's database.
    fn start_the_submission_worker_in(scratch: &std::path::Path) {
        bir_core::platform::set_device_dir_override(Some(scratch.to_path_buf()));
        let layout = bir_core::rooms::Layout::at(scratch);
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        crate::account_gate::set_unlocked(true);
        crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "example.test".into(),
        )
        .unwrap();
        assert_eq!(
            db::app_database_path(),
            layout.legacy_database(),
            "the scratch room database"
        );
        assert!(
            bir_core::db::test_environment(),
            "the key stays off the keychain"
        );
        assert!(!submission_worker_started(), "nothing runs before launch");

        open_database_at_launch();
        assert!(submission_worker_started(), "the launch started the worker");

        with_database(|db| {
            db.create_taxpayer(new_taxpayer("123456788", "Worker Trading Corp"))
                .map_err(db_error)?;
            let mut profile = db
                .list_profiles()
                .map_err(db_error)?
                .into_iter()
                .next()
                .expect("the created profile");
            profile.test_notification_enabled = true;
            db.save_profile(profile).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        wake_submission_worker();

        let heartbeat = || {
            with_database(|db| {
                Ok(db
                    .list_active_alerts(None)
                    .map_err(db_error)?
                    .iter()
                    .any(|alert| alert.kind == db::alert_kinds::CRON_HEARTBEAT))
            })
            .unwrap()
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !heartbeat() {
            assert!(
                std::time::Instant::now() < deadline,
                "the submission worker never ticked on the shell's database"
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    // ---------- one engine after another in one process ----------
    //
    // An Android process outlives a Back-exit or a swipe from Recents, and the
    // next launch starts a new engine (a new thread with its own database
    // slot) in the same process; an iPhone or iPad scene that reconnects does
    // the same. Each test runs in a child process of its own (the worker slot
    // is the process's), on a scratch database, with the dry run. An engine
    // here is a thread that opens the database through the launch the door
    // uses and is ended by the call the door's guard makes.

    const ENGINE_CHILD: &str = "BIR_ENGINE_LIFECYCLE_CHILD_SCRATCH";

    fn run_engine_child(name: &str) {
        if std::env::var_os(ENGINE_CHILD).is_some() {
            return;
        }
        let scratch = ScratchDir::new("engines");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("bir_module::tests::{name}"),
                "--nocapture",
            ])
            .current_dir(scratch.path())
            .env(ENGINE_CHILD, scratch.path())
            .env(
                "BIR_DATABASE_PATH",
                scratch.path().join("data").join("bir_data.db"),
            )
            // A child that installs the app's logger writes its files here, at info.
            .env("BIR_LOG_DIR", scratch.path().join("logs"))
            .env("RUST_LOG", "info")
            .env("EBIR_TEST_ENV", "1")
            .env("BIR_AUTH_BYPASS", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .env_remove("BIR_SFTP_HOST")
            .env_remove("BIR_RELAY_URL")
            .env_remove("BUWIZ_RELAY_SEND")
            .status()
            .unwrap();
        assert!(status.success(), "{name}: the child failed");
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("child-done"))
                .ok()
                .as_deref(),
            Some("ok"),
            "{name}: the child ran to its end"
        );
    }

    /// The child's scratch folder, after the checks that it runs on a scratch
    /// database, never the live one, and never sends anywhere.
    fn engine_child() -> Option<std::path::PathBuf> {
        let scratch = std::path::PathBuf::from(std::env::var_os(ENGINE_CHILD)?);
        assert_eq!(
            db::app_database_path(),
            scratch.join("data").join("bir_data.db"),
            "the scratch database"
        );
        assert!(
            bir_core::db::test_environment(),
            "the key stays off the keychain"
        );
        assert!(bir_core::transport::is_sftp_dry_run(), "the dry run");
        Some(scratch)
    }

    /// What the door's `ShutdownGuard` does when an engine thread ends.
    struct EngineEnd;

    impl Drop for EngineEnd {
        fn drop(&mut self) {
            shutdown_for_quit();
            // A test engine's end stands for the process end; the next test engine is a new
            // process. Production lifts the fence by booting another door engine, which these
            // direct engine launches do not model.
            reset_submission_worker_quitting_for_test();
        }
    }

    /// Run `body` as one engine: a thread of its own, the launch first (the
    /// database and the submission worker), its end last.
    fn engine<R: Send>(body: impl FnOnce() -> R + Send) -> R {
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _end = EngineEnd;
                    open_database_at_launch();
                    body()
                })
                .join()
                .expect("the engine thread")
        })
    }

    /// Nobody in this process holds the owner lock: a fresh open takes it.
    fn owner_lock_is_free() -> bool {
        bir_core::db::try_acquire_live_owner_lock(&db::app_database_path()).is_ok()
    }

    /// Juana Santos, TIN 000-123-453-00000, the demo taxpayer, email tracking off.
    fn demo_profile() -> bir_core::profile::TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Juana Santos",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "rdo_code": "040",
            "line_of_business": "Retail",
            "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600",
            "phone": "0280000000",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01"
        }))
        .unwrap()
    }

    const ENGINE_YEAR: u16 = 2024;

    /// Queue the demo taxpayer's 1601C for `month` in this engine, and wake its worker.
    fn queue_1601c(month: u8) -> bir_core::forms::form_1601c::Form1601CDraft {
        let profile = demo_profile();
        let mut draft = bir_core::forms::form_1601c::Form1601CDraft::new_from_profile(
            &profile,
            ENGINE_YEAR,
            month,
        );
        draft.any_taxes_withheld = false;
        draft.transition_to_queued().expect("the demo 1601C queues");
        with_database(|db| {
            if db.list_profiles().map_err(db_error)?.is_empty() {
                db.save_profile(profile.clone()).map_err(db_error)?;
            }
            db.save_queued_1601c_draft(&draft).map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        wake_submission_worker();
        draft
    }

    fn stored_1601c(month: u8) -> bir_core::forms::form_1601c::Form1601CDraft {
        with_database(|db| {
            db.get_1601c_draft(&demo_profile().tin.full(), ENGINE_YEAR, month)
                .map_err(db_error)
        })
        .unwrap()
        .expect("the 1601C row")
    }

    fn job_key_1601c(month: u8) -> String {
        // The worker files keys under the fixed room's prefix in single-room and test mode (F6).
        bir_core::background_cron::room_job_key(
            &bir_core::background_cron::fixed_room_key(),
            &bir_core::background_cron::submission_job_key(
                "1601C",
                &demo_profile().tin.full(),
                ENGINE_YEAR,
                Some(month),
                None,
            ),
        )
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "never: {what}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Three engines in one process, one after the other: each one's launch
    /// starts a worker of its own, each queues a return, and each one's worker
    /// sends it (the dry run). After each end the worker is gone and the owner
    /// lock is free, so the next engine opens the database. (The second engine
    /// used to have no worker at all, silently, and the third was refused the
    /// database.)
    #[test]
    fn one_engine_after_another_each_sends_what_it_queued() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("one_engine_after_another_each_sends_what_it_queued");
        let Some(scratch) = engine_child() else {
            return;
        };
        for month in 1..=3u8 {
            engine(|| {
                assert!(
                    submission_worker_runs_for_this_engine(),
                    "engine {month}: the launch started its own worker"
                );
                assert!(!owner_lock_released(), "engine {month}: it holds the lock");
                queue_1601c(month);
                wait_until(&format!("engine {month} sent its 1601C"), || {
                    stored_1601c(month).status == bir_core::forms::FilingStatus::Submitted
                });
                let sent = stored_1601c(month);
                assert!(sent.submitted_dry_run, "engine {month}: a dry run");
                for earlier in 1..month {
                    assert_eq!(
                        stored_1601c(earlier).status,
                        bir_core::forms::FilingStatus::Submitted,
                        "engine {month}: the earlier engines' returns stay sent"
                    );
                }
            });
            assert!(
                !submission_worker_started(),
                "engine {month}: its worker went with it"
            );
            assert!(
                owner_lock_released(),
                "engine {month}: its database was closed"
            );
            assert!(
                owner_lock_is_free(),
                "engine {month}: the lock is free for the next"
            );
        }
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// A quit (or an update's restart) ends the process's sending whoever started the worker: called on a thread that
    /// did not start it, it stops it all the same. Before, it stopped nothing there, and the worker ran on until its
    /// own engine ended. The database is not the quit's to close there: it belongs to its engine's thread, stays open
    /// (the owner lock held) while that engine lives, and closes at its end.
    #[test]
    fn a_quit_on_another_thread_stops_the_worker() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("a_quit_on_another_thread_stops_the_worker");
        let Some(scratch) = engine_child() else {
            return;
        };
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _end = EngineEnd;
                    open_database_at_launch();
                    assert!(
                        submission_worker_runs_for_this_engine(),
                        "the engine's worker"
                    );
                    scope
                        .spawn(shutdown_for_quit)
                        .join()
                        .expect("the quit on another thread");
                    assert!(!submission_worker_started(), "the quit stopped it");
                    assert!(
                        !owner_lock_released(),
                        "the engine's database is still open"
                    );
                    assert!(!owner_lock_is_free(), "and its owner lock still held");
                    assert!(
                        database_handle().is_ok(),
                        "the engine still uses its database"
                    );
                })
                .join()
                .expect("the engine");
        });
        assert!(owner_lock_released(), "closed at the engine's end");
        assert!(owner_lock_is_free(), "the engine's end freed the lock");
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// The door's end guard is a thread local, armed before the engine first
    /// logs, so at the thread's end the logger's own per-thread buffer is
    /// destroyed before the guard runs. Here the end logs (the worker is
    /// another engine's) with the app's logger and panic hook installed: before,
    /// that log line panicked, the panic hook's own log line panicked again and
    /// the process aborted (14 screen-test files on macOS). Now the engine ends,
    /// the other engine's worker runs on, and that engine's end frees the lock.
    #[test]
    fn an_engine_end_that_logs_while_its_thread_goes_does_not_abort() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("an_engine_end_that_logs_while_its_thread_goes_does_not_abort");
        let Some(scratch) = engine_child() else {
            return;
        };
        assert!(bir_core::logging::install(
            bir_core::logging::InstallOptions {
                stdout: true,
                developer_mode: false,
                default_filter: "info",
            }
        ));

        struct DoorGuard;
        impl Drop for DoorGuard {
            fn drop(&mut self) {
                let _ = std::panic::catch_unwind(shutdown_at_engine_end);
            }
        }
        thread_local! {
            static ARMED: DoorGuard = const { DoorGuard };
        }

        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _end = EngineEnd;
                    open_database_at_launch();
                    assert!(
                        submission_worker_runs_for_this_engine(),
                        "engine A started the worker"
                    );
                    scope
                        .spawn(|| {
                            // As the door boots an engine: the slots, the guard, then the first log line.
                            prepare_engine();
                            ARMED.with(|_| {});
                            tracing::info!("engine B boots");
                        })
                        .join()
                        .expect("engine B's thread ends without a panic");
                    assert!(
                        submission_worker_runs_for_this_engine(),
                        "engine B's end left engine A's worker running"
                    );
                })
                .join()
                .expect("engine A");
        });
        assert!(
            !submission_worker_started(),
            "engine A's worker went with it"
        );
        assert!(owner_lock_is_free(), "engine A's end freed the lock");
        let logs = std::fs::read_dir(scratch.join("logs"))
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default())
            .collect::<String>();
        assert!(
            logs.contains("an engine without a submission worker of its own ended"),
            "engine B's end said why it stopped nothing"
        );
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// An engine ends while its worker is sending (a relay on this computer
    /// that takes the request and never answers): the worker is dropped within
    /// the bound, the return keeps its claim and "upload started", its job key
    /// is gone, and the database closes. The next engine's worker finds the
    /// claim and does not send it again: the relay saw one request in all,
    /// what a desktop relaunch after a quit mid-send does.
    #[test]
    fn an_engine_ended_mid_send_abandons_the_send_and_the_next_does_not_resend() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("an_engine_ended_mid_send_abandons_the_send_and_the_next_does_not_resend");
        let Some(scratch) = engine_child() else {
            return;
        };
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", relay.local_addr().unwrap());
        // Uploads the relay took (health checks are not counted).
        let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = requests.clone();
        // Answers the health check before the claim; takes each upload and never answers it.
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut held = Vec::new();
            for mut stream in relay.incoming().flatten() {
                let mut head = [0u8; 4096];
                let Ok(read) = stream.read(&mut head) else {
                    continue;
                };
                if head[..read].starts_with(b"GET /v1/health") {
                    let body = format!(
                        r#"{{"service":"{}","version":1,"ok":true,"mock":true}}"#,
                        bir_core::transport::MOCK_RELAY_SERVICE
                    );
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    continue;
                }
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                held.push(stream);
            }
        });
        bir_core::config::force(bir_core::transport::RELAY_URL_ENV, Some(&url));

        let month = 4;
        let key = job_key_1601c(month);
        let ending = engine(|| {
            queue_1601c(month);
            wait_until("the send reached the relay", || {
                requests.load(std::sync::atomic::Ordering::SeqCst) == 1
            });
            assert!(stored_1601c(month).submission_put_started_at.is_some());
            assert!(
                bir_core::background_cron::get_active_jobs()
                    .lock()
                    .unwrap()
                    .contains(&key),
                "the send is in flight"
            );
            std::time::Instant::now()
        });
        let took = ending.elapsed();
        assert!(
            took < WORKER_STOP_BOUND + WORKER_DROP_GRACE * 2,
            "the engine ended within the bound: {took:?}"
        );
        assert!(!submission_worker_started());
        assert!(
            !bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .contains(&key),
            "the abandoned send's key is gone"
        );
        assert!(
            owner_lock_is_free(),
            "the lock is free after a send was dropped"
        );

        engine(|| {
            assert!(
                submission_worker_runs_for_this_engine(),
                "the next engine has a worker"
            );
            let claimed = stored_1601c(month);
            assert_eq!(claimed.status, bir_core::forms::FilingStatus::Queued);
            assert!(claimed.submission_claim_token.is_some(), "the claim stays");
            assert!(
                claimed.submission_put_started_at.is_some(),
                "upload started stays"
            );
            assert!(claimed.submitted_at.is_none());
            // Ticks: the wake, then another wake a moment later.
            wake_submission_worker();
            std::thread::sleep(std::time::Duration::from_secs(2));
            wake_submission_worker();
            std::thread::sleep(std::time::Duration::from_secs(2));
            assert_eq!(
                requests.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "the claimed return was not sent again"
            );
            let after = stored_1601c(month);
            assert_eq!(after.submission_claim_token, claimed.submission_claim_token);
            assert_eq!(after.status, bir_core::forms::FilingStatus::Queued);
        });
        assert!(owner_lock_is_free());
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// The desktop quit and the update install: one engine, `shutdown_for_quit`
    /// on request, the worker stopped within the bound and the lock released;
    /// a second call does nothing. While something else still holds the
    /// handle, the lock is not released and `owner_lock_released` says so (the
    /// update does not relaunch); it is free once that goes.
    #[test]
    fn a_desktop_quit_stops_the_worker_and_releases_the_lock() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("a_desktop_quit_stops_the_worker_and_releases_the_lock");
        let Some(scratch) = engine_child() else {
            return;
        };
        engine(|| {
            assert!(submission_worker_runs_for_this_engine());
            let quit = std::time::Instant::now();
            shutdown_for_quit();
            assert!(quit.elapsed() < WORKER_STOP_BOUND, "{:?}", quit.elapsed());
            assert!(!submission_worker_started());
            assert!(owner_lock_released());
            assert!(owner_lock_is_free());
            shutdown_for_quit();
            assert!(owner_lock_released());
        });

        let held = engine(|| {
            let held = database_handle().unwrap();
            shutdown_for_quit();
            assert!(
                !submission_worker_started(),
                "the worker stops all the same"
            );
            assert!(!owner_lock_released(), "the update would not relaunch");
            held
        });
        assert!(!owner_lock_is_free(), "still held");
        drop(held);
        assert!(owner_lock_is_free(), "free once the last holder is gone");
        assert!(owner_lock_released());

        // A slow holder (a blocking call that outlived the worker's runtime)
        // that lets go within the wait: the database closes at the quit.
        engine(|| {
            let slow = database_handle().unwrap();
            let holder = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                drop(slow);
            });
            let quit = std::time::Instant::now();
            shutdown_for_quit();
            assert!(
                quit.elapsed() < RELEASE_WAIT + std::time::Duration::from_secs(1),
                "{:?}",
                quit.elapsed()
            );
            assert!(owner_lock_released(), "closed once the slow holder let go");
            assert!(owner_lock_is_free());
            holder.join().unwrap();
        });
        // A quit on another thread: `a_quit_on_another_thread_stops_the_worker`.
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// Two engines one after the other on ONE thread (a host that reuses its
    /// engine thread): the first's quit stops its worker and closes the
    /// database, and the second's launch on the same thread starts a worker of
    /// its own, which sends what the second queues.
    #[test]
    fn two_engines_on_one_thread_each_send_what_they_queued() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("two_engines_on_one_thread_each_send_what_they_queued");
        let Some(scratch) = engine_child() else {
            return;
        };
        engine(|| {
            for month in [5u8, 6] {
                if month == 6 {
                    open_database_at_launch();
                }
                assert!(
                    submission_worker_runs_for_this_engine(),
                    "month {month}: this engine's worker"
                );
                queue_1601c(month);
                wait_until(&format!("the 1601C for month {month} was sent"), || {
                    stored_1601c(month).status == bir_core::forms::FilingStatus::Submitted
                });
                shutdown_for_quit();
                assert!(
                    !submission_worker_started(),
                    "month {month}: the worker went"
                );
                assert!(owner_lock_released(), "month {month}: closed");
                assert!(owner_lock_is_free(), "month {month}: the lock is free");
                // This direct launch stands for a fresh process rather than a door engine boot.
                reset_submission_worker_quitting_for_test();
            }
        });
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    /// "Try again" on the locked card: an engine whose launch found the
    /// database held by the engine before it is refused until that one ends;
    /// then the next call opens it, and finishes the launch with a worker of
    /// its own.
    #[test]
    fn a_launch_that_found_the_database_held_finishes_on_the_next_open() {
        if crate::test_isolation::isolate() {
            return;
        }
        run_engine_child("a_launch_that_found_the_database_held_finishes_on_the_next_open");
        let Some(scratch) = engine_child() else {
            return;
        };
        let (first_opened, wait_for_open) = std::sync::mpsc::channel::<()>();
        let (first_ended, wait_for_first) = std::sync::mpsc::channel::<()>();
        let (second_refused, first_may_end) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                engine(move || {
                    assert!(submission_worker_runs_for_this_engine());
                    first_opened.send(()).unwrap();
                    first_may_end.recv().unwrap();
                });
                first_ended.send(()).unwrap();
            });
            scope.spawn(move || {
                wait_for_open.recv().unwrap();
                engine(move || {
                    let refused = profile_names_or_error();
                    assert!(refused.contains("already open"), "{refused}");
                    assert!(
                        !submission_worker_runs_for_this_engine(),
                        "no database, no worker"
                    );
                    second_refused.send(()).unwrap();
                    wait_for_first.recv().unwrap();
                    // Try again.
                    assert_eq!(profile_names_or_error(), "[]");
                    assert!(
                        submission_worker_runs_for_this_engine(),
                        "the launch finished: this engine's worker runs"
                    );
                });
            });
        });
        assert!(!submission_worker_started());
        assert!(owner_lock_is_free());
        std::fs::write(scratch.join("child-done"), "ok").unwrap();
    }

    fn profile_names_or_error() -> String {
        match with_database(|db| db.list_profiles().map_err(db_error)) {
            Ok(profiles) => format!(
                "{:?}",
                profiles.iter().map(|p| &p.full_name).collect::<Vec<_>>()
            ),
            Err(error) => error.message().to_owned(),
        }
    }

    // ---------- export_profile ----------

    #[tokio::test]
    async fn downloaded_profile_export_uses_the_save_panels_result_shape() {
        let result = downloaded_export(Box::pin(async { Ok(None) }))
            .await
            .unwrap();
        assert_eq!(to_json(&result), serde_json::json!({ "kind": "cancelled" }));
        let result = downloaded_export(Box::pin(async { Ok(Some("Files: profile.zip".into())) }))
            .await
            .unwrap();
        assert_eq!(
            to_json(&result),
            serde_json::json!({ "kind": "exported", "path": "Files: profile.zip" })
        );
        let result = downloaded_export(Box::pin(async {
            Err("The export sheet could not open.".into())
        }))
        .await;
        assert_eq!(
            result.unwrap_err().to_string(),
            "The export sheet could not open."
        );
    }

    /// `export_profile_to` writes `TIN`'s archive under the bir-core gate:
    /// a PIN'd taxpayer refuses — no PIN, wrong PIN — before the file
    /// exists, and the right PIN writes it.
    #[test]
    fn export_profile_to_needs_a_pinned_taxpayers_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        let scratch = ScratchDir::new("export");
        let archive = scratch.path().join("profile.zip");

        let refusal = export_profile_to(TIN, None, &archive).unwrap_err();
        assert_eq!(
            refusal.message(),
            "This profile's PIN is required to export it."
        );
        assert!(!archive.exists(), "a refused export left a file");

        let refusal = export_profile_to(TIN, Some("1234"), &archive).unwrap_err();
        assert_eq!(refusal.message(), "Wrong PIN.");
        assert!(!archive.exists(), "a refused export left a file");

        let answer = to_json(&export_profile_to(TIN, Some("0817"), &archive).unwrap());
        assert_eq!(
            answer,
            serde_json::json!({ "kind": "exported", "path": archive.display().to_string() })
        );
        assert!(archive.exists());
    }

    /// A taxpayer without a PIN exports ungated — `None` or a stray PIN —
    /// and an authenticator alone is not a PIN.
    #[test]
    fn export_profile_to_exports_ungated_without_a_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("export-open");
        let archive = scratch.path().join("profile.zip");
        assert_eq!(
            to_json(&export_profile_to(TIN, None, &archive).unwrap())["kind"],
            "exported"
        );
        assert!(archive.exists());

        set_taxpayer_totp(&args(vec![s(ROOT), s(SECRET), s(&current_code(SECRET))])).unwrap();
        let archive = scratch.path().join("totp-only.zip");
        assert_eq!(
            to_json(&export_profile_to(TIN, None, &archive).unwrap())["kind"],
            "exported"
        );
    }

    /// The page cannot choose the file. The registered verb refuses a call
    /// past `(tin, pin)` — a path included — and a non-string `pin` before
    /// a dialog opens; `export_profile_to` is no verb at all.
    #[test]
    fn export_profile_refuses_anything_past_the_pin() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let module = module();
        assert!(module.has("export_profile"));
        assert!(!module.has("export_profile_to"), "not a verb");
        for call in [
            args(vec![s(TIN), s("0817"), s("/tmp/chosen.zip")]),
            args(vec![
                s(TIN),
                json(serde_json::json!({"path": "/tmp/chosen.zip"})),
            ]),
        ] {
            match module.begin("export_profile", &call) {
                Ok(_) => panic!("export_profile answered a call with a path"),
                Err(refusal) => assert_eq!(
                    refusal.message(),
                    "export_profile takes no path; the host opens the save dialog"
                ),
            }
        }
    }

    /// Past the argument checks, both verbs hand the panel to GPUI, never to
    /// a blocking dialog: with no running app there is nothing to open it on,
    /// so the call refuses at once instead of spinning a modal run loop, and
    /// nothing is written or imported.
    #[test]
    fn file_dialog_verbs_need_a_running_app() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let module = module();
        for (verb, call) in [
            ("export_profile", args(vec![s(TIN)])),
            ("import_archive", args(vec![])),
        ] {
            assert!(module.is_async(verb), "{verb} answers a promise");
            match module.begin(verb, &call) {
                Ok(_) => panic!("{verb} started without an app"),
                Err(refusal) => assert_eq!(
                    refusal.message(),
                    "no app is running to open the file dialog"
                ),
            }
        }
    }

    /// A PIN'd taxpayer's verb refusals happen before any dialog and share
    /// `verify_taxpayer_pin`'s limiter: no PIN is the required refusal, a
    /// wrong PIN counts, six in a row lock the account — the right PIN
    /// waits — and a missing PIN is not a try.
    #[test]
    fn export_profile_wrong_pins_share_the_taxpayer_lockout() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        set_taxpayer_pin(&args(vec![s(ROOT), s("0817")])).unwrap();
        // `map(drop)`: the future is not `Debug`; only the refusal matters.
        let attempt = |pin: &str| export_profile(&args(vec![s(TIN), s(pin)])).map(drop);
        let none = || export_profile(&args(vec![s(TIN)])).map(drop);

        assert_eq!(
            none().unwrap_err().message(),
            "This profile's PIN is required to export it."
        );
        for _ in 0..5 {
            assert_eq!(attempt("1111").unwrap_err().message(), "Wrong PIN.");
        }
        // Not a try: the required refusal still answers, not the lockout.
        assert_eq!(
            none().unwrap_err().message(),
            "This profile's PIN is required to export it."
        );
        let sixth = attempt("1111").unwrap_err();
        assert!(sixth.message().contains("Too many wrong tries"), "{sixth}");
        assert!(
            attempt("0817")
                .unwrap_err()
                .message()
                .contains("Too many wrong tries"),
            "the right PIN waits too"
        );
    }

    // ---------- import: never a send, never a duplicate (issue #643) ----------

    /// A copy of `base` with the named entries replaced or added.
    fn tampered_archive(
        base: &std::path::Path,
        scratch: &ScratchDir,
        name: &str,
        replacements: &[(&str, String)],
    ) -> std::path::PathBuf {
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        {
            let file = std::fs::File::open(base).unwrap();
            let mut zip = zip::ZipArchive::new(file).unwrap();
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).unwrap();
                let entry_name = entry.name().to_string();
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
                entries.push((entry_name, bytes));
            }
        }
        for (key, value) in replacements {
            entries.retain(|(entry_name, _)| entry_name != key);
            entries.push((key.to_string(), value.clone().into_bytes()));
        }
        let out = scratch.path().join(name);
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&out).unwrap());
        for (entry_name, bytes) in entries {
            writer
                .start_file(entry_name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, &bytes).unwrap();
        }
        writer.finish().unwrap();
        out
    }

    /// `drafts.json` content holding one return row.
    fn drafts_json(
        form_code: &str,
        taxable_year: i64,
        quarter: Option<i64>,
        status: &str,
        data_json: &str,
        updated_at: &str,
    ) -> String {
        serde_json::json!([{
            "form_code": form_code,
            "taxable_year": taxable_year,
            "quarter": quarter,
            "status": status,
            "data_json": data_json,
            "updated_at": updated_at,
        }])
        .to_string()
    }

    fn insert_draft(
        form_code: &str,
        taxable_year: i64,
        quarter: Option<i64>,
        status: &str,
        data_json: &str,
        updated_at: &str,
    ) {
        with_database(|db| {
            db.conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, status, data_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    (
                        ARCHIVE_TIN,
                        form_code,
                        taxable_year,
                        quarter,
                        status,
                        data_json,
                        updated_at,
                    ),
                )
                .map_err(|error| db_error(error))?;
            Ok(())
        })
        .unwrap();
    }

    /// Every (id, status, data_json) of the return, in id order.
    fn draft_rows(form_code: &str, taxable_year: i64) -> Vec<(i64, String, String)> {
        with_database(|db| {
            let mut statement = db
                .conn_for_tests()
                .prepare(
                    "SELECT id, status, data_json FROM form_drafts
                     WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3 ORDER BY id",
                )
                .map_err(|error| db_error(error))?;
            let rows = statement
                .query_map((ARCHIVE_TIN, form_code, taxable_year), |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })
                .map_err(|error| db_error(error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| db_error(error))?;
            Ok(rows)
        })
        .unwrap()
    }

    /// A profile archive of ARCHIVE_TIN whose `drafts.json` is `drafts`.
    fn archive_with_drafts(scratch: &ScratchDir, name: &str, drafts: String) -> std::path::PathBuf {
        let base = profile_archive(scratch);
        tampered_archive(&base, scratch, name, &[("drafts.json", drafts)])
    }

    /// Fault 1: a backup holding an older copy of a return already further
    /// along never puts its status or data back.
    #[test]
    fn an_import_never_lowers_a_returns_status() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("never-lowers");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Submitted",
            "{\"current\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(
            &scratch,
            "never-lowers.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Queued",
                "{\"stale\":true}",
                "2026-01-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (rows[0].1.as_str(), rows[0].2.as_str()),
            ("Submitted", "{\"current\":true}"),
            "an import never lowers a status or overwrites its data: {rows:?}"
        );
    }

    /// Fault 2: a return Queued in the file is a send nobody pressed; it
    /// comes in as a Draft.
    #[test]
    fn a_queued_return_in_the_file_comes_in_as_a_draft() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("queued-as-draft");
        let archive = archive_with_drafts(
            &scratch,
            "queued.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Queued",
                "{\"data\":true}",
                "2026-01-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].1, "Draft",
            "an import is never a send: the file's Queued comes in as Draft"
        );
    }

    /// Fault 3: an annual return's NULL quarter never conflicts, so the file's
    /// row must be matched by its period and updated in place, never inserted
    /// as a second row.
    #[test]
    fn an_import_updates_a_null_quarter_return_in_place_never_a_second_row() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("null-quarter");
        insert_draft(
            "1700",
            2025,
            None,
            "Draft",
            "{\"current\":true}",
            "2026-06-01 00:00:00",
        );
        let before = draft_rows("1700", 2025);
        assert_eq!(before.len(), 1);
        let archive = archive_with_drafts(
            &scratch,
            "null-quarter.zip",
            drafts_json(
                "1700",
                2025,
                None,
                "Draft",
                "{\"file\":true}",
                "2026-07-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("1700", 2025);
        assert_eq!(rows.len(), 1, "a second row for the same return: {rows:?}");
        assert_eq!(rows[0].0, before[0].0, "updated in place by id");
    }

    /// Fault 4: an older file never overwrites the year's facts or the year's
    /// forms list.
    #[test]
    fn year_facts_and_the_yearly_forms_list_survive_an_older_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("older-file");
        with_database(|db| {
            db.conn_for_tests()
                .execute(
                    "INSERT INTO year_facts (tin, taxable_year, facts_json, updated_at)
                     VALUES (?1, 2025, '{\"line_of_business\":\"NEW\"}', '2026-06-01 00:00:00')",
                    (ARCHIVE_TIN,),
                )
                .map_err(|error| db_error(error))?;
            Ok(())
        })
        .unwrap();
        let base = profile_archive(&scratch);
        let archive = tampered_archive(
            &base,
            &scratch,
            "older.zip",
            &[
                (
                    "year_facts.json",
                    serde_json::json!({
                        "2025": {
                            "line_of_business": "OLD",
                            "updated_at": "2026-01-01 00:00:00"
                        }
                    })
                    .to_string(),
                ),
                (
                    "yearly_forms.json",
                    serde_json::json!({ "2025": ["2551Q"] }).to_string(),
                ),
            ],
        );
        // The database's own forms list for the year, written now.
        with_database(|db| {
            let set = bir_core::forms::PerYearFormsSet::from_codes(
                2025,
                ["2551Q", "1701Q"],
                bir_core::forms::FormSetSource::Manual,
            );
            db.save_per_year_forms(ARCHIVE_TIN, 2025, &set)
                .map_err(db_error)?;
            Ok(())
        })
        .unwrap();
        import_archive_from(&archive).unwrap();
        with_database(|db| {
            let facts: String = db
                .conn_for_tests()
                .query_row(
                    "SELECT facts_json FROM year_facts WHERE tin = ?1 AND taxable_year = 2025",
                    (ARCHIVE_TIN,),
                    |row| row.get(0),
                )
                .map_err(|error| db_error(error))?;
            assert!(
                facts.contains("NEW"),
                "an older file overwrote the year facts: {facts}"
            );
            let forms = db
                .active_form_codes_for_year(ARCHIVE_TIN, 2025)
                .map_err(db_error)?;
            assert!(
                forms.iter().any(|code| code == "1701Q"),
                "an older file overwrote the year's forms list: {forms:?}"
            );
            Ok(())
        })
        .unwrap();
    }

    /// The claim protection is what does it: the same file row over the same
    /// return without a claim replaces, rank and time both for it.
    #[test]
    fn a_row_without_a_claim_is_replaced_by_a_newer_submitted() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("no-claim-control");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Draft",
            "{\"current\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(
            &scratch,
            "no-claim.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Submitted",
                "{\"file\":true}",
                "2026-07-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(
            (rows.len(), rows[0].1.as_str(), rows[0].2.as_str()),
            (1, "Submitted", "{\"file\":true}"),
            "the positive control: {rows:?}"
        );
    }

    /// Fault 5: a row in the middle of being sent — it holds a claim token —
    /// is never replaced.
    #[test]
    fn a_row_holding_a_claim_token_is_never_replaced() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("claim-token");
        with_database(|db| {
            db.conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, status, data_json, updated_at)
                     VALUES (?1, '2551Q', 2026, 1, 'Queued',
                             '{\"current\":true,\"submission_claim_token\":\"claim-token-1\",\"submission_claimed_at\":\"2026-06-01 00:00:00\"}',
                             '2026-06-01 00:00:00')",
                    (ARCHIVE_TIN,),
                )
                .map_err(|error| db_error(error))?;
            Ok(())
        })
        .unwrap();
        let archive = archive_with_drafts(
            &scratch,
            "claim.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Submitted",
                "{\"file\":true}",
                "2026-07-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].2,
            "{\"current\":true,\"submission_claim_token\":\"claim-token-1\",\"submission_claimed_at\":\"2026-06-01 00:00:00\"}",
            "a row mid-send was replaced: {rows:?}"
        );
    }

    /// An old-format archive without any `updated_at` still imports. Where
    /// the database has nothing yet it comes in whole; over an existing row
    /// the undated copy counts as older than any existing row, so nothing is
    /// lowered and no newer work is overwritten.
    #[test]
    fn an_old_format_archive_without_updated_at_still_imports() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("old-format");
        let legacy_drafts = serde_json::json!([{
            "form_code": "2551Q",
            "taxable_year": 2026,
            "quarter": 1,
            "status": "Queued",
            "data_json": "{\"legacy\":true}"
        }])
        .to_string();
        let archive = archive_with_drafts(&scratch, "old-format.zip", legacy_drafts.clone());
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].1, "Draft",
            "a legacy Queued still comes in as a Draft"
        );
        let stored: serde_json::Value = serde_json::from_str(&rows[0].2).unwrap();
        assert_eq!(stored["legacy"], true, "{stored}");
        assert_eq!(stored["status"], "Draft", "{stored}");

        // A same-status undated copy never replaces the row that is here.
        setup();
        let scratch = ScratchDir::new("old-format-older");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Draft",
            "{\"current\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(&scratch, "old-format-older.zip", legacy_drafts.clone());
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].2, "{\"current\":true}",
            "an undated copy counts as older than any existing row: {rows:?}"
        );

        // And a row further along is never overwritten by an undated copy.
        setup();
        let scratch = ScratchDir::new("old-format-submitted");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Submitted",
            "{\"current\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(&scratch, "old-format-submitted.zip", legacy_drafts);
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(
            (rows.len(), rows[0].1.as_str(), rows[0].2.as_str()),
            (1, "Submitted", "{\"current\":true}"),
            "{rows:?}"
        );
    }

    /// Two open-ended returns of one year — told apart by period_key —
    /// survive their own backup: a re-import into the same database updates
    /// in place, and an import into an empty one brings both in.
    #[test]
    fn two_open_ended_returns_never_collapse_on_import() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("open-ended");
        // A source database holding two 0605 returns of one year.
        let source = Database::open_ephemeral().unwrap();
        source
            .create_taxpayer(new_taxpayer("987654320", "Archived Holdings Inc"))
            .unwrap();
        for (period_key, amount) in [("O1", 100), ("O2", 200)] {
            source
                .conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, period_key, status, data_json, updated_at)
                     VALUES (?1, '0605', 2025, NULL, ?2, 'Draft', ?3, '2026-06-01 00:00:00')",
                    (
                        ARCHIVE_TIN,
                        period_key,
                        format!("{{\"period\":\"{period_key}\",\"amount\":{amount}}}"),
                    ),
                )
                .unwrap();
        }
        let archive = scratch.path().join("open-ended.zip");
        bir_core::export::export_profile_data(&source, ARCHIVE_TIN, &archive, None).unwrap();
        drop(source);

        // The same two rows in the open database, one edited since.
        with_database(|db| {
            for (period_key, amount) in [("O1", 100), ("O2", 200)] {
                db.conn_for_tests()
                    .execute(
                        "INSERT INTO form_drafts
                            (tin, form_code, taxable_year, quarter, period_key, status, data_json, updated_at)
                         VALUES (?1, '0605', 2025, NULL, ?2, 'Draft', ?3, '2026-06-01 00:00:00')",
                        (
                            ARCHIVE_TIN,
                            period_key,
                            format!("{{\"period\":\"{period_key}\",\"amount\":{amount}}}"),
                        ),
                    )
                    .map_err(|error| db_error(error))?;
            }
            Ok(())
        })
        .unwrap();
        import_archive_from(&archive).unwrap();
        let rows = with_database(|db| {
            let mut statement = db
                .conn_for_tests()
                .prepare(
                    "SELECT period_key, data_json FROM form_drafts
                     WHERE tin = ?1 AND form_code = '0605' AND taxable_year = 2025 ORDER BY period_key",
                )
                .map_err(|error| db_error(error))?;
            let rows = statement
                .query_map((ARCHIVE_TIN,), |row| {
                    Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|error| db_error(error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| db_error(error))?;
            Ok(rows)
        })
        .unwrap();
        assert_eq!(rows.len(), 2, "one row per open-ended period: {rows:?}");
        assert!(
            rows.iter().any(|(key, _)| key.as_deref() == Some("O1"))
                && rows.iter().any(|(key, _)| key.as_deref() == Some("O2")),
            "O1 and O2 both survive: {rows:?}"
        );

        // Into an empty database both come in.
        setup();
        import_archive_from(&archive).unwrap();
        let count = with_database(|db| {
            let count: i64 = db
                .conn_for_tests()
                .query_row(
                    "SELECT COUNT(*) FROM form_drafts WHERE tin = ?1 AND form_code = '0605' AND taxable_year = 2025",
                    (ARCHIVE_TIN,),
                    |row| row.get(0),
                )
                .map_err(|error| db_error(error))?;
            Ok(count)
        })
        .unwrap();
        assert_eq!(count, 2, "both open-ended returns imported");
    }

    /// An old archive without period_key over more than one candidate inserts
    /// nothing and replaces nothing: the row counts as unmatched.
    #[test]
    fn an_old_archive_row_over_several_candidates_is_never_guessed() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("no-key-multi");
        with_database(|db| {
            for period_key in ["O1", "O2"] {
                db.conn_for_tests()
                    .execute(
                        "INSERT INTO form_drafts
                            (tin, form_code, taxable_year, quarter, period_key, status, data_json, updated_at)
                         VALUES (?1, '0605', 2025, NULL, ?2, 'Draft', ?3, '2026-06-01 00:00:00')",
                        (
                            ARCHIVE_TIN,
                            period_key,
                            format!("{{\"period\":\"{period_key}\"}}"),
                        ),
                    )
                    .map_err(|error| db_error(error))?;
            }
            Ok(())
        })
        .unwrap();
        // A legacy archive row: no period_key, no updated_at.
        let base = profile_archive(&scratch);
        let archive = tampered_archive(
            &base,
            &scratch,
            "legacy-multi.zip",
            &[(
                "drafts.json",
                serde_json::json!([{
                    "form_code": "0605",
                    "taxable_year": 2025,
                    "quarter": null,
                    "status": "Draft",
                    "data_json": "{\"stale\":true}"
                }])
                .to_string(),
            )],
        );
        let result = import_archive_from(&archive).unwrap();
        let json = to_json(&result);
        let rows = draft_rows("0605", 2025);
        assert_eq!(rows.len(), 2, "nothing inserted: {rows:?}");
        assert!(
            rows.iter().all(|(_, _, data)| !data.contains("stale")),
            "nothing replaced: {rows:?}"
        );
        assert_eq!(
            json["unmatched"],
            serde_json::json!(1),
            "counted as could not be matched: {json}"
        );
    }

    /// A queued return comes in editable: the stored data is back to Draft
    /// with the send's claim, retry and filing fields cleared, the way the
    /// app's own revert puts a send back.
    #[test]
    fn a_queued_return_comes_in_editable_not_stuck() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("not-stuck");
        let lifecycle = serde_json::json!({
            "status": "Queued",
            "tin": "98765432000000",
            "taxable_year": 2026,
            "quarter": 1,
            "item15_total": 1000.0,
            "profile_baseline": {"/zip_code": "1200"},
            "submitted_at": "2026-05-01 00:00:00",
            "submitted_dry_run": false,
            "submitted_via_relay": true,
            "relay_receipt": "r1",
            "confirmed_at": null,
            "receipt_id": null,
            "submission_filename": "f.iaf",
            "submitted_payload": "payload",
            "queued_submission_fingerprint": "fp",
            "queue_authorization": {"pin": true},
            "submission_claim_lease_until": "2026-05-01 00:30:00",
            "submission_put_started_at": "2026-05-01 00:05:00",
            "submission_attempts": 2,
            "submission_error": "boom",
            "next_retry_at": "2026-05-01 01:00:00"
        })
        .to_string();
        let archive = archive_with_drafts(
            &scratch,
            "not-stuck.zip",
            serde_json::json!([{
                "form_code": "2551Q",
                "taxable_year": 2026,
                "quarter": 1,
                "status": "Queued",
                "data_json": lifecycle,
                "updated_at": "2026-05-01 00:00:00"
            }])
            .to_string(),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].1, "Draft");
        let stored: serde_json::Value = serde_json::from_str(&rows[0].2).unwrap();
        assert_eq!(stored["status"], "Draft", "the stored status: {stored}");
        for key in [
            "submission_claim_token",
            "submission_claimed_at",
            "submission_error",
            "next_retry_at",
            "queued_submission_fingerprint",
            "submitted_at",
        ] {
            assert!(
                stored.get(key).is_none_or(|v| v.is_null()),
                "{key} survives the revert: {stored}"
            );
        }
        assert_eq!(stored["submission_attempts"], 0, "{stored}");
        assert_eq!(
            stored["item15_total"], 1000.0,
            "the return itself stays: {stored}"
        );
    }

    /// Rank does not beat time across an amendment: the file's Submitted
    /// original never replaces a newer in-place amendment of the return.
    #[test]
    fn a_submitted_original_never_replaces_a_newer_amendment() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("amendment");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Draft",
            "{\"is_amended\":true,\"item15_total\":2000.0}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(
            &scratch,
            "amendment.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Submitted",
                "{\"item15_total\":1000.0}",
                "2026-05-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].2, "{\"is_amended\":true,\"item15_total\":2000.0}",
            "the amendment was silently lost: {rows:?}"
        );
        assert_eq!(rows[0].1, "Draft", "{rows:?}");
    }

    /// A timestamp written with a zone compares as its instant: the newer
    /// file applies.
    #[test]
    fn a_zoned_timestamp_compares_as_its_instant() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("zoned");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Draft",
            "{\"old\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(
            &scratch,
            "zoned.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Draft",
                "{\"new\":true}",
                "2026-07-01T00:00:00Z",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(
            rows[0].2, "{\"new\":true}",
            "a zoned timestamp parses: {rows:?}"
        );
    }

    /// The verb answers what the import did.
    #[test]
    fn the_import_answers_its_counts() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("counts");
        let archive = archive_with_drafts(
            &scratch,
            "counts.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Draft",
                "{\"a\":1}",
                "2026-01-01 00:00:00",
            ),
        );
        let json = to_json(&import_archive_from(&archive).unwrap());
        // The draft and the base archive's submission both come in, and the
        // profile counts too: a restore that wrote the profile must never
        // say nothing was restored.
        assert_eq!(json["restored"], serde_json::json!(3), "{json}");
        assert_eq!(json["kept_newer"], serde_json::json!(0), "{json}");
    }

    /// The import still imports: a strictly newer file at the same status
    /// replaces the row's data in place.
    #[test]
    fn a_newer_file_at_the_same_status_still_imports() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        let scratch = ScratchDir::new("newer-imports");
        insert_draft(
            "2551Q",
            2026,
            Some(1),
            "Draft",
            "{\"old\":true}",
            "2026-06-01 00:00:00",
        );
        let archive = archive_with_drafts(
            &scratch,
            "newer.zip",
            drafts_json(
                "2551Q",
                2026,
                Some(1),
                "Draft",
                "{\"new\":true}",
                "2026-07-01 00:00:00",
            ),
        );
        import_archive_from(&archive).unwrap();
        let rows = draft_rows("2551Q", 2026);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            rows[0].2, "{\"new\":true}",
            "a strictly newer file no longer imports: {rows:?}"
        );
    }

    #[test]
    fn unchecked_receipt_evidence_has_no_authentication_banner() {
        if crate::test_isolation::isolate() {
            return;
        }
        let receipt = bir_core::db::SubmissionReceipt {
            id: None,
            filename: "123456789000-1601C-102026.xml".to_string(),
            tin: "123456789000".to_string(),
            form_type: "1601C".to_string(),
            period: "102026".to_string(),
            received_date: "2026-11-13".to_string(),
            received_time: "07:13:00".to_string(),
            source_from: None,
            raw_text: "receipt".to_string(),
            raw_html: None,
            email_received_at: None,
            authentication: None,
            created_at: None,
        };
        assert_eq!(receipt_authentication_line(&receipt), None);
    }

    #[test]
    fn client_scope_tin_roots_are_read_by_characters_and_digits() {
        if crate::test_isolation::isolate() {
            return;
        }
        assert_eq!(tin_root_chars("123456788").as_deref(), Some("123456788"));
        assert_eq!(tin_root_chars("123-456-788").as_deref(), Some("123456788"));
        assert_eq!(tin_root_chars("12345678é"), None);
        assert_eq!(tin_root_chars("12345678a"), None);
    }
}

#[cfg(test)]
mod lock_tests;

#[cfg(test)]
mod reader_tests;
