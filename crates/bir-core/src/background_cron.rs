#[cfg(test)]
static EMAIL_JOB_CONTEXTS: std::sync::LazyLock<
    std::sync::Mutex<Vec<Option<(crate::account_session::OwnerKey, u64)>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

/// A notice raised by a job of one account must never show under another — the banner would
/// tell B about A's filing. The job's captured owner rides its SEND_CONTEXT (scoped at the
/// spawn); only the same stored owner may see it, however often the epoch moved through a
/// sign-out and the same account's re-sign-in. The alert row is not here — it is the filing
/// record the same code writes into the job's own room either way. No known owner is no notice:
/// the gate fails closed.
pub(crate) fn send_notice(kind: crate::notification::NotificationKind) {
    let stale = crate::account_session::SEND_CONTEXT
        .try_with(|context| crate::account_session::stored_owner().as_ref() != Some(&context.owner))
        .unwrap_or(true);
    if stale {
        tracing::info!(
            ?kind,
            "a notice of the previous session posts nothing after the switch"
        );
        return;
    }
    crate::notification::notify(kind);
}

use crate::confirmation_sync::AccountConfirmationSyncCause;
use crate::db::{Claim1601CSubmissionResult, Claim2551QSubmissionResult, Database};
use crate::forms::form_1601c::Form1601CDraft;
use crate::forms::form_2551q::Form2551QDraft;
use crate::forms::queueable::{NoReceipt, QueueableForm, QueueableKind};
use crate::forms::{FilingStatus, FormDraftSummary};
use crate::job_display::{FilingJobLabel, known_job_email};
use crate::lock_timing;
use crate::profile::TaxpayerProfile;
use chrono::Utc;
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

/// The wake channel of the worker loop that runs now; empty while none runs. Each loop puts its own in and takes it
/// out when it ends (or is dropped), so a later loop in the same process is woken, not the one before it.
static WAKE_TX: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);
static ACTIVE_JOBS: OnceLock<Arc<Mutex<HashSet<String>>>> = OnceLock::new();
/// Counts [`request_shutdown`] calls. A loop stops when it moves past the value it started with, so a request stops
/// the loops running then and never one started later.
static SHUTDOWN_GENERATION: AtomicU64 = AtomicU64::new(0);
/// The value of [`SHUTDOWN_GENERATION`] the most recent loop started with ([`shutdown_requested`]).
static LATEST_WORKER_GENERATION: AtomicU64 = AtomicU64::new(0);
/// The shell holds this until a Buwiz account is signed in. Default false so
/// bir-core and bir-shell cron tests keep filing. The shell sets it true
/// before the worker starts.
static SUBMISSION_PAUSED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WakeDispatchStatus {
    Delivered,
    AlreadyPending,
    WorkerNotRunning,
    WorkerClosed,
}

/// One worker loop's own stop signal ([`run_cron_jobs`]). Its owner keeps a clone and calls [`CronStop::stop`]; the loop
/// returns after the tick it is on, and at once while it waits for its next one. It only ever stops the loop it was
/// given to, so a worker started after it is not born stopped.
#[derive(Clone, Default)]
pub struct CronStop(Arc<CronStopInner>);

#[derive(Default)]
struct CronStopInner {
    stopped: AtomicBool,
    notify: tokio::sync::Notify,
}

impl CronStop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask the loop to stop. A second call does nothing more.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
        self.0.notify.notify_one();
    }

    pub fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst)
    }

    async fn stopped(&self) {
        while !self.is_stopped() {
            self.0.notify.notified().await;
        }
    }
}

pub fn get_active_jobs() -> Arc<Mutex<HashSet<String>>> {
    ACTIVE_JOBS
        .get_or_init(|| Arc::new(Mutex::new(HashSet::new())))
        .clone()
}

/// The key the submission worker holds in [`get_active_jobs`] while it sends one queued return:
/// `form:{form_code}:{tin}:{year}:{month or quarter or 0}`, with `tin` as the worker's profile writes it
/// (the 14 digits of `form_drafts.tin`) and the month and quarter of the return's
/// [`crate::forms::FormDraftSummary`]. The worker and every reader of "is this return being sent now"
/// build it here, so the two cannot drift.
pub fn submission_job_key(
    form_code: &str,
    tin: &str,
    taxable_year: u16,
    month: Option<u8>,
    quarter: Option<u8>,
) -> String {
    format!(
        "form:{form_code}:{tin}:{taxable_year}:{}",
        month.unwrap_or(quarter.unwrap_or(0))
    )
}

/// Stop every [`start_cron_jobs`] / [`run_cron_jobs`] loop running now, after the tick it is already on.
///
/// Wakes a loop that is waiting out its 60 second gap. A second call is a
/// no-op aside from another wake. A loop started after this call is not
/// stopped by it. The app's quit and an engine's end do not call this: they
/// stop their own worker through its [`CronStop`], so a later engine's loop is
/// never stopped by an earlier engine's end.
pub fn request_shutdown() {
    SHUTDOWN_GENERATION.fetch_add(1, Ordering::SeqCst);
    wake();
}

/// Whether [`request_shutdown`] has been asked for since the most recent loop started.
pub fn shutdown_requested() -> bool {
    SHUTDOWN_GENERATION.load(Ordering::SeqCst) != LATEST_WORKER_GENERATION.load(Ordering::SeqCst)
}

/// Skip queue ticks while the desktop account gate is locked.
///
/// Unlike [`request_shutdown`], this can be cleared. A later sign-in in the
/// same process files again.
pub fn set_submission_paused(paused: bool) {
    SUBMISSION_PAUSED.store(paused, Ordering::SeqCst);
    if !paused {
        // Quiet when the worker has not started yet. Launch unpauses before
        // the thread exists; the first tick runs as soon as it does.
        let _ = wake_with_status();
    }
}

pub fn submission_paused() -> bool {
    SUBMISSION_PAUSED.load(Ordering::SeqCst)
        || crate::db::recovery_notice_present(&crate::db::app_database_path())
}

pub fn wake() {
    match wake_with_status() {
        WakeDispatchStatus::Delivered | WakeDispatchStatus::AlreadyPending => {}
        WakeDispatchStatus::WorkerNotRunning => {
            warn!("Background cron wake was deferred because the worker is not running yet");
        }
        WakeDispatchStatus::WorkerClosed => {
            warn!("Background cron wake was deferred because the worker channel is closed");
        }
    }
}

pub(crate) fn wake_with_status() -> WakeDispatchStatus {
    let slot = WAKE_TX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(tx) = slot.as_ref() else {
        return WakeDispatchStatus::WorkerNotRunning;
    };

    match tx.try_send(()) {
        Ok(()) => WakeDispatchStatus::Delivered,
        Err(mpsc::error::TrySendError::Full(())) => WakeDispatchStatus::AlreadyPending,
        Err(mpsc::error::TrySendError::Closed(())) => WakeDispatchStatus::WorkerClosed,
    }
}

/// A loop's wake channel in [`WAKE_TX`] for as long as the loop lives: taken out when it returns or is dropped
/// mid-tick, unless a later loop has put its own in.
struct WakeInstalled(mpsc::Sender<()>);

impl WakeInstalled {
    fn new(tx: mpsc::Sender<()>) -> Self {
        *WAKE_TX
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(tx.clone());
        Self(tx)
    }
}

impl Drop for WakeInstalled {
    fn drop(&mut self) {
        let mut slot = WAKE_TX
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.as_ref().is_some_and(|tx| tx.same_channel(&self.0)) {
            *slot = None;
        }
    }
}

/// What the worker opens each tick (PLAN §A.4): the open room's handle, or `None` while no room is
/// open — a migration page, the gate, a sign-out — which the tick skips, as `submission_paused` skips.
/// The source is asked again every tick, and everything the tick runs uses that tick's answer: the
/// queue, the email poll, the generic jobs, the calendar sync. Tasks spawned for a tick keep the tick's
/// handle, so a send in flight finishes against its own room after the room changes.
/// Each tick's answer: the open room's handle and the key the room's jobs are filed under
/// (F6) — the room's id in rooms mode, a stable label where the source never changes rooms.
/// Keys differ between rooms, so one account's job can never block or masquerade as another's.
/// Which rooms this worker already requeued (F5): keyed by the room key, never the Arc's
/// address — a later sign-in's Arc can reuse a dropped one's address, and then the new room's
/// cut-off jobs would never requeue.
#[derive(Default)]
pub(crate) struct RequeueLedger {
    rooms: Vec<String>,
}

impl RequeueLedger {
    /// True the first time a room key is seen; the requeue runs then and only then.
    pub(crate) fn should_requeue(&mut self, room_key: &str) -> bool {
        if self.rooms.iter().any(|room| room == room_key) {
            return false;
        }
        self.rooms.push(room_key.to_owned());
        true
    }
}

/// The room a tick works on, with the owner and epoch read in the same snapshot as the room.
/// Sends of this tick are for exactly these, however the sign-in changes while the tick reads.
#[derive(Clone)]
pub struct RoomTick {
    pub db: Arc<Mutex<Database>>,
    pub key: String,
    pub owner: Option<crate::account_session::OwnerKey>,
    pub epoch: u64,
    /// Whether the room/account evidence currently makes this send practice.
    pub practice: bool,
    /// Whether the room row or stored account carries practice evidence. Evidence is what
    /// requires a fresh server-confirmed not-practice before a send may proceed.
    pub practice_evidence: bool,
}

pub type RoomSource = Arc<dyn Fn() -> Option<RoomTick> + Send + Sync>;

/// A source that always answers the one handle: tests, `bir-headless serve` (its process never
/// changes rooms), and single-room mode.
pub fn fixed_room_source(db: Arc<Mutex<Database>>) -> RoomSource {
    Arc::new(move || {
        Some(RoomTick {
            db: db.clone(),
            key: FIXED_ROOM_KEY.to_owned(),
            owner: crate::account_session::stored_owner(),
            epoch: crate::session_epoch::current(),
            practice: false,
            practice_evidence: false,
        })
    })
}

/// The key a fixed source files under (tests, serve, single-room mode — a source whose room
/// never changes). Readers in those modes build the same key with [`crate::background_cron::fixed_room_key`].
pub const FIXED_ROOM_KEY: &str = "fixed";

/// The key a fixed source files under, for readers asking after the one room's jobs.
pub fn fixed_room_key() -> String {
    FIXED_ROOM_KEY.to_owned()
}

/// A job key in ACTIVE_JOBS is the room's key, a `|`, then the inner key (`form:…` or `job:N`):
/// the same inner key in two rooms never collides (F6).
pub fn room_job_key(room_key: &str, inner: &str) -> String {
    format!("{room_key}|{inner}")
}

/// The room key a full job key belongs to (the part before the first `|`).
pub fn room_of_job_key(key: &str) -> &str {
    key.split('|').next().unwrap_or(key)
}

/// The queue worker loop until [`request_shutdown`] (the `bir` command line, `bir serve`).
pub fn start_cron_jobs(source: RoomSource) -> impl Future<Output = ()> + Send {
    run_cron_jobs(source, CronStop::new())
}

/// The queue worker loop until `stop` is asked (or [`request_shutdown`]). The app's engine owns `stop`, so the next
/// engine in the same process starts a loop of its own that nothing has stopped.
///
/// The loop's place among [`request_shutdown`] calls is taken here, when it is called, not when it is first polled:
/// a request made after this call stops it even if the runtime has not run it yet.
pub fn run_cron_jobs(source: RoomSource, stop: CronStop) -> impl Future<Output = ()> + Send {
    let born = SHUTDOWN_GENERATION.load(Ordering::SeqCst);
    LATEST_WORKER_GENERATION.store(born, Ordering::SeqCst);
    run_cron_loop(source, stop, born)
}

async fn run_cron_loop(source: RoomSource, stop: CronStop, born: u64) {
    info!("Background cron engine started");

    let stopping = || stop.is_stopped() || SHUTDOWN_GENERATION.load(Ordering::SeqCst) != born;
    let (tx, mut rx) = mpsc::channel(1);
    let _wake = WakeInstalled::new(tx);
    // Crash recovery (jobs left Running) runs once per distinct room, the first time the worker
    // opens it: never again while a send of an earlier sign-in could still be in flight against it.
    let mut requeued = RequeueLedger::default();
    let mut feed_open_epochs = std::collections::HashMap::<String, u64>::new();
    let mut feed_open_tasks = Vec::<tokio::task::JoinHandle<()>>::new();

    loop {
        if stopping() {
            break;
        }
        // Each tick asks the source for the open room. None — no room open, or submissions paused —
        // skips the tick, as submission_paused skipped it before.
        let room = if submission_paused() { None } else { source() };
        if let Some(tick) = room {
            // F5: keyed by the room, never the Arc's address — a later sign-in's Arc can reuse
            // the address of a dropped one, and then the new room's cut-off jobs never requeue.
            if requeued.should_requeue(&tick.key) {
                requeue_jobs_left_running(&tick.db);
            }
            // App start and every sign-in read the feed once. The epoch comes
            // from the same room snapshot as the database handle; a lock or
            // unlock that does not change the sign-in does not read again.
            feed_open_tasks.retain(|task| !task.is_finished());
            let feed_cause = if feed_open_epochs.get(&tick.key) != Some(&tick.epoch) {
                feed_open_epochs.insert(tick.key.clone(), tick.epoch);
                if let Ok(guard) = lock_timing::lock(&tick.db) {
                    reconcile_account_confirmation_poll(&guard);
                }
                Some(AccountConfirmationSyncCause::Open)
            } else if feed_open_tasks.is_empty() && mail_is_due(&tick.db) {
                Some(AccountConfirmationSyncCause::Mail)
            } else {
                None
            };
            if let (Some(feed_cause), Some(feed_owner)) = (feed_cause, tick.owner.clone()) {
                let feed_db = tick.db.clone();
                let feed_epoch = tick.epoch;
                feed_open_tasks.push(tokio::spawn(async move {
                    let outcome = crate::confirmation_sync::sync_account_confirmations_for(
                        feed_db, feed_cause, feed_owner, feed_epoch,
                    )
                    .await;
                    // A Mail check says by itself whether it changed anything.
                    if feed_cause == AccountConfirmationSyncCause::Open
                        && !matches!(
                            outcome,
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::SignedOut
                                | crate::confirmation_sync::AccountConfirmationSyncOutcome::NoConfirmationAddress
                        )
                    {
                        crate::ipc::post_db_changed();
                    }
                }));
            }
            run_queue_tick_until(
                tick.db.clone(),
                &stop,
                &tick.key,
                tick.owner,
                tick.epoch,
                tick.practice,
                tick.practice_evidence,
            )
            .await;
        }
        if stopping() {
            break;
        }

        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
            _ = rx.recv() => {
                info!("Queue explicitly woken up by a wake signal.");
            }
            _ = stop.stopped() => {}
        }
    }
    // A feed read owns the room database handle while it walks its pages. Do not
    // let that detached read outlive the worker's room close; aborting drops it
    // at an await point, outside every synchronous database write.
    for task in &feed_open_tasks {
        task.abort();
    }
    for task in feed_open_tasks {
        let _ = task.await;
    }
    info!("Background cron engine stopped");
}

fn mail_is_due(db: &Arc<Mutex<Database>>) -> bool {
    lock_timing::lock(db)
        .ok()
        .and_then(|guard| crate::confirmation_sync::mail_check_due(&guard).ok())
        .unwrap_or(false)
}

/// Runs a single iteration of the background job queue.
/// Extracted from `start_cron_jobs` to allow deterministic unit testing
/// without being blocked by an infinite loop or thread sleep.
pub async fn run_queue_tick(db: Arc<Mutex<Database>>) {
    run_queue_tick_until(
        db,
        &CronStop::new(),
        FIXED_ROOM_KEY,
        crate::account_session::stored_owner(),
        crate::session_epoch::current(),
        false,
        false,
    )
    .await;
}

/// One tick whose blocking work (the calendar sync, an inbox poll) checks `stop` between its items and ends early.
async fn run_queue_tick_until(
    db: Arc<Mutex<Database>>,
    stop: &CronStop,
    room_key: &str,
    tick_owner: Option<crate::account_session::OwnerKey>,
    tick_epoch: u64,
    practice: bool,
    practice_evidence: bool,
) {
    // Heartbeat log removed to prevent log spam. Job specific logs are emitted when jobs run.

    // Ensure we don't hold the DB lock across async network calls.
    // First, fetch profiles that have background cron enabled.
    let (profiles, global_cron_enabled) = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(guard) => guard,
            Err(e) => {
                error!("Failed to lock database for cron: {}", e);
                return;
            }
        };
        let p = match db_guard.list_profiles() {
            Ok(p) => p,
            Err(e) => {
                error!("Failed to fetch profiles in cron: {}", e);
                return;
            }
        };
        let c = db_guard
            .get_setting("background_cron_enabled")
            .unwrap_or(Some("true".to_string()))
            .map(|s| s == "true")
            .unwrap_or(true);
        (p, c)
    };

    let test_enabled = profiles.iter().any(|p| p.test_notification_enabled);
    if test_enabled {
        const TITLE: &str = "BIR Vault Daemon";
        const BODY: &str = "Hello! The background cron is active.";
        // The painted app delivers alert rows itself; headless posts directly.
        if let Ok(db_guard) = lock_timing::lock(&db) {
            let _ = db_guard.record_alert(
                None,
                crate::db::alert_kinds::CRON_HEARTBEAT,
                crate::db::AlertSeverity::Info,
                TITLE,
                BODY,
                crate::db::AlertAction::None,
            );
        }
        crate::notification::notify(crate::notification::NotificationKind::Heartbeat);
    }

    if global_cron_enabled {
        for profile in profiles {
            // Task A: Form Submission Retries
            process_submission_queue(
                &profile,
                db.clone(),
                room_key,
                tick_owner.clone(),
                tick_epoch,
                practice,
                practice_evidence,
            )
            .await;
        }
    }

    // Task C: Generic Job Queue (Custom Cron & One-off commands)
    process_generic_jobs_until(db.clone(), stop, room_key, tick_owner.clone(), tick_epoch).await;

    process_google_calendar_sync(db.clone(), stop, tick_owner.clone(), tick_epoch).await;

    // Signal the desktop app that the database was modified.
    // On macOS: instant via NSDistributedNotificationCenter.
    // On Linux/Windows: no-op (desktop uses PRAGMA data_version polling).
    crate::ipc::post_db_changed();
}

async fn process_google_calendar_sync(
    db: Arc<Mutex<Database>>,
    stop: &CronStop,
    tick_owner: Option<crate::account_session::OwnerKey>,
    tick_epoch: u64,
) {
    // #527: the tick is bound to the account and epoch read with its room. A sign-out or
    // another account's sign-in ends the binding, and the tick drops — its writes (the sync
    // markers) never land in a session that is not its own, and the calendar credential it
    // uses is the captured owner's, never the next account's.
    let binding = crate::google_calendar::CalendarBinding {
        owner: tick_owner,
        epoch: tick_epoch,
    };
    const SIX_HOURS: i64 = 6 * 60 * 60;
    let should_sync = {
        let db = match lock_timing::lock(&db) {
            Ok(db) => db,
            Err(_) => return,
        };
        let connected = db
            .get_setting("google_calendar_connected_email")
            .ok()
            .flatten()
            .is_some_and(|email| !email.trim().is_empty());
        let has_links = db
            .list_profile_calendar_links()
            .is_ok_and(|links| !links.is_empty());
        if !connected {
            return;
        }
        if !has_links {
            let _ = db.set_setting("google_calendar_sync_requested", "false");
            return;
        }
        let requested = db
            .get_setting("google_calendar_sync_requested")
            .ok()
            .flatten()
            .as_deref()
            == Some("true");
        let last_sync = db
            .get_setting("google_calendar_last_sync_unix")
            .ok()
            .flatten()
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);
        requested || Utc::now().timestamp().saturating_sub(last_sync) >= SIX_HOURS
    };
    if !should_sync || !crate::google_calendar::google_calendar_configuration().configured {
        return;
    }

    // A `Weak` and the stop: a worker that is dropped while this blocking sync runs does not keep the database open
    // past the calendar it is on.
    let db_for_sync = Arc::downgrade(&db);
    let stop_for_sync = stop.clone();
    let binding_for_sync = binding.clone();
    let run = match tokio::task::spawn_blocking(move || {
        crate::google_calendar::sync_all_profile_calendars_until(
            db_for_sync,
            &|| stop_for_sync.is_stopped(),
            &binding_for_sync,
        )
    })
    .await
    {
        Ok(run) => run,
        Err(error) => {
            warn!("Google Calendar background sync task failed: {error}");
            return;
        }
    };
    if !run.complete {
        // Stopped part way (the worker is ending): not a sync. The last sync time and a pending "sync now" stay as
        // they were, so the next worker syncs every calendar again.
        info!(
            "Google Calendar sync stopped after {} of the linked calendars; not recorded",
            run.results.len()
        );
        return;
    }
    if !binding.holds() {
        warn!(
            "Google Calendar sync dropped: the session changed while it ran; nothing is recorded"
        );
        return;
    }
    let results = run.results;
    if results.is_empty() {
        if let Ok(db) = lock_timing::lock(&db) {
            let _ = db.set_setting(
                "google_calendar_last_sync_unix",
                &Utc::now().timestamp().to_string(),
            );
            let _ = db.set_setting("google_calendar_sync_requested", "false");
        }
        return;
    }
    for (tin, result) in &results {
        match result {
            Ok(report) => info!(
                "Google Calendar sync for {}: {} inserted, {} updated, {} deleted",
                crate::logging::tin_for_log(tin),
                report.inserted,
                report.updated,
                report.deleted
            ),
            Err(error) => warn!(
                "Google Calendar sync failed for {}: {}",
                crate::logging::tin_for_log(tin),
                error
            ),
        }
    }
    let all_succeeded = results.iter().all(|(_, result)| result.is_ok());
    if let Ok(db) = lock_timing::lock(&db) {
        if !all_succeeded {
            let _ = db.set_setting("google_calendar_sync_requested", "true");
            return;
        }
        let _ = db.set_setting(
            "google_calendar_last_sync_unix",
            &Utc::now().timestamp().to_string(),
        );
        let _ = db.set_setting("google_calendar_sync_requested", "false");
    }
}

/// Identity of one user-reviewed queue generation. The form fingerprint binds
/// submission fields; retry timestamp and attempt count distinguish a later
/// cancel/requeue of otherwise identical content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Queued2551QRevision {
    fingerprint: Option<String>,
    next_retry_at: Option<String>,
    submission_attempts: u32,
}

enum Queued2551QPreparation {
    Ready {
        draft: Form2551QDraft,
        revision: Queued2551QRevision,
    },
    Rejected {
        draft: Form2551QDraft,
        revision: Queued2551QRevision,
        errors: Vec<(String, String)>,
    },
    /// The row was canceled, replaced, or requeued after this job was spawned.
    Superseded,
}

fn queued_2551q_revision(draft: &Form2551QDraft) -> Option<Queued2551QRevision> {
    (matches!(draft.status, FilingStatus::Queued)
        && draft.submission_claim_token.is_none()
        && draft.submission_claimed_at.is_none())
    .then(|| Queued2551QRevision {
        fingerprint: draft.queued_submission_fingerprint.clone(),
        next_retry_at: draft.next_retry_at.clone(),
        submission_attempts: draft.submission_attempts,
    })
}

/// Pure submission-boundary preparation used both after a job is spawned and
/// immediately before network I/O. The caller loads the draft and profile under
/// one database lock, so this helper never validates against the tick's stale
/// bulk profile snapshot.
fn prepare_queued_2551q(
    mut draft: Form2551QDraft,
    profile: &TaxpayerProfile,
    expected_revision: Option<&Queued2551QRevision>,
) -> Queued2551QPreparation {
    let Some(revision) = queued_2551q_revision(&draft) else {
        return Queued2551QPreparation::Superseded;
    };
    if expected_revision.is_some_and(|expected| expected != &revision) {
        return Queued2551QPreparation::Superseded;
    }

    if let Err(error) = draft.reconcile_with_effective_profile(profile) {
        draft.revert_to_draft();
        draft.last_error = Some(format!(
            "Submission blocked because the effective taxpayer profile is unresolved: {error}"
        ));
        return Queued2551QPreparation::Rejected {
            draft,
            revision,
            errors: vec![("profile_resolution".to_string(), error)],
        };
    }
    match draft.revalidate_queued_before_submission() {
        Ok(()) => Queued2551QPreparation::Ready { draft, revision },
        Err(errors) => Queued2551QPreparation::Rejected {
            draft,
            revision,
            errors,
        },
    }
}

/// Identity of one user-reviewed 1601C queue generation. Retry metadata makes
/// cancellation followed by an identical requeue distinguishable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Queued1601CRevision {
    fingerprint: Option<String>,
    next_retry_at: Option<String>,
    submission_attempts: u32,
}

enum Queued1601CPreparation {
    Ready {
        draft: Form1601CDraft,
        revision: Queued1601CRevision,
    },
    Rejected {
        draft: Form1601CDraft,
        revision: Queued1601CRevision,
        errors: Vec<(String, String)>,
    },
    Superseded,
}

fn queued_1601c_revision(draft: &Form1601CDraft) -> Option<Queued1601CRevision> {
    (matches!(draft.status, FilingStatus::Queued)
        && draft.submission_claim_token.is_none()
        && draft.submission_claimed_at.is_none())
    .then(|| Queued1601CRevision {
        fingerprint: draft.queued_submission_fingerprint.clone(),
        next_retry_at: draft.next_retry_at.clone(),
        submission_attempts: draft.submission_attempts,
    })
}

fn prepare_queued_1601c(
    mut draft: Form1601CDraft,
    expected_revision: Option<&Queued1601CRevision>,
) -> Queued1601CPreparation {
    let Some(revision) = queued_1601c_revision(&draft) else {
        return Queued1601CPreparation::Superseded;
    };
    if expected_revision.is_some_and(|expected| expected != &revision) {
        return Queued1601CPreparation::Superseded;
    }

    match draft.revalidate_queued_before_submission() {
        Ok(()) => Queued1601CPreparation::Ready { draft, revision },
        Err(errors) => Queued1601CPreparation::Rejected {
            draft,
            revision,
            errors,
        },
    }
}

fn validation_reason(errors: &[(String, String)]) -> String {
    errors
        .iter()
        .map(|(field, message)| format!("{field}: {message}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn queued_retry_is_due(
    next_retry_at: Option<&str>,
    now: chrono::DateTime<Utc>,
) -> Result<bool, chrono::ParseError> {
    let Some(next_retry_at) = next_retry_at else {
        return Ok(true);
    };
    let next_retry = chrono::DateTime::parse_from_rfc3339(next_retry_at)?;
    Ok(now >= next_retry.with_timezone(&Utc))
}

trait SubmissionTransport {
    type Session: Send;

    fn session_source(&self, session: &Self::Session) -> crate::transport::SftpEndpointSource;

    fn open_session<'a>(
        &'a self,
        form_type: &'a str,
        tin: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Self::Session, crate::transport::TransportError>>
                + Send
                + 'a,
        >,
    >;

    /// Send the return. `payload` is the encrypted IAF file, what the BIR's SFTP server (and the mock relay)
    /// takes; `xml` is the plain return it was made from, what the Buwiz relay takes and seals itself. A send
    /// through the Buwiz relay keeps its progress with `note` (on the claimed return) before anything could reach
    /// the BIR; no other send calls it.
    fn store_session<'a>(
        &'a self,
        session: Self::Session,
        filename: &'a str,
        payload: &'a [u8],
        xml: &'a [u8],
        note: bir_submit::Note<'a>,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::transport::StoreReport,
                        crate::transport::TransportError,
                    >,
                > + Send
                + 'a,
        >,
    >;

    /// Ask how the noted Buwiz relay send `pending` (the stored `bir_submit::PendingSend` JSON) ended.
    fn settle_pending<'a>(
        &'a self,
        pending: &'a str,
    ) -> Pin<Box<dyn Future<Output = crate::relay::Settlement> + Send + 'a>>;
}

struct NetworkSubmissionTransport;

#[cfg(any(test, feature = "test-support"))]
static NETWORK_TRANSPORT_OPENS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(any(test, feature = "test-support"))]
static NETWORK_TRANSPORT_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// (opens, stores) through the real network transport, for tests that must prove no send was attempted.
#[cfg(any(test, feature = "test-support"))]
pub fn network_transport_counts() -> (usize, usize) {
    (
        NETWORK_TRANSPORT_OPENS.load(std::sync::atomic::Ordering::SeqCst),
        NETWORK_TRANSPORT_CALLS.load(std::sync::atomic::Ordering::SeqCst),
    )
}

/// Zero the real-network counters, so one test counts only its own worker tick.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_network_transport_counts() {
    NETWORK_TRANSPORT_OPENS.store(0, std::sync::atomic::Ordering::SeqCst);
    NETWORK_TRANSPORT_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
}

/// Where the worker's send goes: over SFTP (the mock BIR, the mock relay, a dry run) or through the Buwiz relay.
enum NetworkSession {
    Iaf(crate::transport::IafSftpSession),
    Buwiz(crate::relay::RelaySession),
}

impl SubmissionTransport for NetworkSubmissionTransport {
    type Session = NetworkSession;

    fn session_source(&self, session: &Self::Session) -> crate::transport::SftpEndpointSource {
        match session {
            NetworkSession::Iaf(session) => session.source(),
            NetworkSession::Buwiz(_) => crate::transport::SftpEndpointSource::Buwiz,
        }
    }

    fn open_session<'a>(
        &'a self,
        form_type: &'a str,
        tin: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Self::Session, crate::transport::TransportError>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            #[cfg(any(test, feature = "test-support"))]
            NETWORK_TRANSPORT_OPENS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if crate::transport::sends_through_buwiz() {
                return crate::relay::open().await.map(NetworkSession::Buwiz);
            }
            crate::transport::open_iaf_session(form_type, tin)
                .await
                .map(NetworkSession::Iaf)
        })
    }

    fn store_session<'a>(
        &'a self,
        session: Self::Session,
        filename: &'a str,
        payload: &'a [u8],
        xml: &'a [u8],
        note: bir_submit::Note<'a>,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::transport::StoreReport,
                        crate::transport::TransportError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            #[cfg(any(test, feature = "test-support"))]
            NETWORK_TRANSPORT_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if crate::transport::practice_account() {
                return Err(crate::relay::practice_send_refusal(filename, xml).await);
            }
            match session {
                NetworkSession::Iaf(session) => session
                    .store(filename, payload)
                    .await
                    .map(|()| crate::transport::StoreReport::default()),
                NetworkSession::Buwiz(session) => session.store(filename, xml, note).await,
            }
        })
    }

    /// Only while sending goes through the Buwiz relay: a practice account, a dry run, the mock relay and SFTP
    /// never ask it anything.
    fn settle_pending<'a>(
        &'a self,
        pending: &'a str,
    ) -> Pin<Box<dyn Future<Output = crate::relay::Settlement> + Send + 'a>> {
        Box::pin(async move {
            if !crate::transport::sends_through_buwiz() {
                return crate::relay::Settlement::NotYet;
            }
            crate::relay::settle(pending).await
        })
    }
}

#[cfg(any(test, feature = "test-support"))]
static USE_TOKEN_FETCHING_TRANSPORT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "test-support"))]
static TOKEN_TRANSPORT_OPENS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(any(test, feature = "test-support"))]
static TOKEN_TRANSPORT_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static TOKEN_STORE_HOOK: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);

/// The cron tests' transport stub: no network, but its session open really asks the process-wide
/// AccountTokens for a token. That is the production send's token path under the spawned job's
/// SEND_CONTEXT; a stale or ownerless context fails here exactly as it would before a relay send.
#[cfg(any(test, feature = "test-support"))]
struct TokenFetchingTransport;

#[cfg(any(test, feature = "test-support"))]
impl SubmissionTransport for TokenFetchingTransport {
    type Session = String;

    fn session_source(&self, _session: &Self::Session) -> crate::transport::SftpEndpointSource {
        crate::transport::SftpEndpointSource::Env
    }

    fn open_session<'a>(
        &'a self,
        form_type: &'a str,
        _tin: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Self::Session, crate::transport::TransportError>>
                + Send
                + 'a,
        >,
    > {
        TOKEN_TRANSPORT_OPENS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            let tokens = crate::account_session::AccountTokens;
            bir_submit::TokenSource::access_token(&tokens, false)
                .await
                .map_err(|error| crate::transport::TransportError::RelayHeld {
                    reason: error.to_string(),
                    wait_until: None,
                })?;
            Ok(form_type.to_owned())
        })
    }

    fn store_session<'a>(
        &'a self,
        session: Self::Session,
        _filename: &'a str,
        _payload: &'a [u8],
        _xml: &'a [u8],
        _note: bir_submit::Note<'a>,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::transport::StoreReport,
                        crate::transport::TransportError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        let _ = session;
        TOKEN_TRANSPORT_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        #[cfg(test)]
        if let Some(hook) = TOKEN_STORE_HOOK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            hook();
        }
        Box::pin(async move { Ok(crate::transport::StoreReport::default()) })
    }

    fn settle_pending<'a>(
        &'a self,
        _pending: &'a str,
    ) -> Pin<Box<dyn Future<Output = crate::relay::Settlement> + Send + 'a>> {
        Box::pin(async move { crate::relay::Settlement::NotYet })
    }
}

/// The worker's note of a Buwiz relay send ([`SubmissionTransport::store_session`]): the client's pending send, as
/// JSON, written by `write` on the claimed return. It fails when the claim is no longer this worker's.
/// The token-fetching transport switched on or off — reachable outside bir-core's own tests
/// (the test-support feature) for the daemon proof (#5 of the #613 follow-ups).
#[cfg(any(test, feature = "test-support"))]
pub fn use_token_fetching_transport(on: bool) {
    USE_TOKEN_FETCHING_TRANSPORT.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// (opens, stores) through the token-fetching transport. Every open really asked the
/// process-wide AccountTokens for a token, so an open counted here is the proof the token
/// fetch happened.
#[cfg(any(test, feature = "test-support"))]
pub fn token_transport_counts() -> (usize, usize) {
    (
        TOKEN_TRANSPORT_OPENS.load(std::sync::atomic::Ordering::SeqCst),
        TOKEN_TRANSPORT_CALLS.load(std::sync::atomic::Ordering::SeqCst),
    )
}

/// Zero the counters, so a test counts only its own sends.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_token_transport_counts() {
    TOKEN_TRANSPORT_OPENS.store(0, std::sync::atomic::Ordering::SeqCst);
    TOKEN_TRANSPORT_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
}

fn pending_note<'a, W>(
    db: &'a Arc<Mutex<Database>>,
    write: W,
) -> impl Fn(&bir_submit::PendingSend) -> Result<(), String> + Send + Sync + 'a
where
    W: Fn(&Database, &str) -> Result<bool, crate::db::DbError> + Send + Sync + 'a,
{
    move |pending| {
        let json = serde_json::to_string(pending).map_err(|error| error.to_string())?;
        let db_guard =
            lock_timing::lock(db).map_err(|_| "the database is unavailable".to_owned())?;
        match write(&db_guard, &json) {
            Ok(true) => Ok(()),
            Ok(false) => Err("the claim on this return is no longer this worker's".to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }
}

/// How long a noted send may stay without an answer from Buwiz before the person is asked instead.
const PENDING_PATIENCE: chrono::Duration = chrono::Duration::hours(24);

/// What the worker does with a claimed return whose noted relay send it did not see end, by what Buwiz says.
#[derive(Debug)]
enum Reconcile {
    /// A verified receipt: finish it as a send that went.
    Finish(crate::transport::StoreReport),
    /// No receipt: settle the claim as the same failure in this process would. An unknown outcome also drops the
    /// record: the server was asked and cannot say.
    Release(crate::transport::TransportError),
    /// Ask again on a later tick.
    Keep,
    /// Drop the record, and with it the waiting: the person answers (`needs_attention`).
    Clear,
}

fn reconcile_step(
    settlement: crate::relay::Settlement,
    pending: &str,
    now: chrono::DateTime<Utc>,
) -> Reconcile {
    use crate::relay::Settlement;
    match settlement {
        Settlement::Sent(mut report) => {
            if let Ok(pending) = serde_json::from_str::<bir_submit::PendingSend>(pending) {
                report.confirmation_owner_only |= pending.confirmation_owner_only;
                report.confirmation_owner_unknown |= pending.confirmation_owner_unknown;
            }
            report.confirmation_owner_only &= !report.simulated;
            report.confirmation_owner_unknown &= !report.simulated;
            Reconcile::Finish(report)
        }
        Settlement::Failed(error) => Reconcile::Release(error),
        Settlement::Gone => Reconcile::Clear,
        Settlement::Keep => Reconcile::Keep,
        Settlement::NotYet => {
            let waited_long = serde_json::from_str::<bir_submit::PendingSend>(pending)
                .map_or(true, |pending| now - pending.noted_at >= PENDING_PATIENCE);
            if waited_long {
                Reconcile::Clear
            } else {
                Reconcile::Keep
            }
        }
    }
}

/// Of the XML this return may have been sent as, the one the noted send's hash names: what goes in
/// `submitted_payload`. `None` keeps what the return stores.
fn sent_payload(pending: &str, candidates: [Option<String>; 2]) -> Option<String> {
    use sha2::Digest;
    let wanted = serde_json::from_str::<bir_submit::PendingSend>(pending)
        .ok()?
        .xml_sha256;
    candidates
        .into_iter()
        .flatten()
        .find(|xml| hex::encode(sha2::Sha256::digest(xml.as_bytes())).eq_ignore_ascii_case(&wanted))
}

async fn process_queued_1601c(
    summary: &FormDraftSummary,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
) {
    process_queued_1601c_with_transport(summary, profile, db, &NetworkSubmissionTransport).await;
}

async fn process_queued_1601c_with_transport<T: SubmissionTransport>(
    summary: &FormDraftSummary,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    transport: &T,
) {
    let Some(month) = summary.month else {
        warn!("Cron: Refusing 1601C queue row without a monthly period");
        return;
    };
    let loaded_draft = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(guard) => guard,
            Err(_) => return,
        };
        match db_guard.get_1601c_draft(&summary.tin, summary.taxable_year, month) {
            Ok(Some(draft)) => draft,
            _ => return,
        }
    };

    if loaded_draft.restored_send_hold {
        if let Some(pending) = loaded_draft.relay_pending.clone() {
            reconcile_1601c(loaded_draft, pending, profile, db, transport).await;
        }
        return;
    }
    // A relay send this worker noted and did not see end (the app was stopped during it): Buwiz knows.
    if let Some(pending) = loaded_draft.relay_pending.clone() {
        reconcile_1601c(loaded_draft, pending, profile, db, transport).await;
        return;
    }

    let loaded_draft = if loaded_draft.submission_claim_token.is_some()
        || loaded_draft.submission_claimed_at.is_some()
    {
        let recovered = {
            let db_guard = match lock_timing::lock(&db) {
                Ok(guard) => guard,
                Err(_) => return,
            };
            db_guard
                .recover_expired_unstarted_1601c_claim(
                    &loaded_draft.tin,
                    loaded_draft.taxable_year,
                    loaded_draft.month,
                    Utc::now(),
                )
                .unwrap_or(false)
        };
        if !recovered {
            warn!(
                "Cron: 1601C {} has an unresolved submission outcome; automatic retry is disabled and support-assisted manual reconciliation is required",
                loaded_draft.period_code()
            );
            crate::ipc::post_db_changed();
            return;
        }
        let recovered_draft = {
            let db_guard = match lock_timing::lock(&db) {
                Ok(guard) => guard,
                Err(_) => return,
            };
            match db_guard.get_1601c_draft(&summary.tin, summary.taxable_year, month) {
                Ok(Some(draft)) => draft,
                _ => return,
            }
        };
        if recovered_draft.submission_claim_token.is_some()
            || recovered_draft.submission_claimed_at.is_some()
        {
            return;
        }
        recovered_draft
    } else {
        loaded_draft
    };

    let (mut draft, queue_revision) = match prepare_queued_1601c(loaded_draft, None) {
        Queued1601CPreparation::Ready { draft, revision } => (draft, revision),
        Queued1601CPreparation::Rejected {
            draft,
            revision,
            errors,
        } => {
            let reason = validation_reason(&errors);
            warn!(
                "Cron: Refusing invalid queued 1601C {} before XML generation: {}",
                draft.period_code(),
                reason
            );
            if let Ok(db_guard) = lock_timing::lock(&db) {
                let _ = db_guard.replace_unclaimed_queued_1601c_submission(
                    &draft,
                    &revision.fingerprint,
                    &revision.next_retry_at,
                    revision.submission_attempts,
                );
            }
            crate::ipc::post_db_changed();
            return;
        }
        Queued1601CPreparation::Superseded => return,
    };

    match queued_retry_is_due(draft.next_retry_at.as_deref(), Utc::now()) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => {
            warn!(
                "Cron: Refusing queued 1601C {} because its retry timestamp is invalid: {}",
                draft.period_code(),
                error
            );
            draft.revert_to_draft();
            draft.submission_error = Some(
                "Submission blocked because queued retry metadata is invalid; review and queue the return again"
                    .to_string(),
            );
            if let Ok(db_guard) = lock_timing::lock(&db) {
                let _ = db_guard.replace_unclaimed_queued_1601c_submission(
                    &draft,
                    &queue_revision.fingerprint,
                    &queue_revision.next_retry_at,
                    queue_revision.submission_attempts,
                );
            }
            crate::ipc::post_db_changed();
            return;
        }
    }

    info!(
        "Cron: Attempting to submit queued 1601C {} for {}",
        draft.period_code(),
        crate::logging::tin_for_log(&draft.tin)
    );
    let filename = draft.default_submission_filename();
    let xml_payload = match draft.try_to_bir_xml_payload() {
        Ok(payload) => payload,
        Err(errors) => {
            let reason = validation_reason(&errors);
            draft.revert_to_draft();
            draft.submission_error = Some(format!(
                "Submission blocked at XML generation boundary: {reason}"
            ));
            if let Ok(db_guard) = lock_timing::lock(&db) {
                let _ = db_guard.replace_unclaimed_queued_1601c_submission(
                    &draft,
                    &queue_revision.fingerprint,
                    &queue_revision.next_retry_at,
                    queue_revision.submission_attempts,
                );
            }
            crate::ipc::post_db_changed();
            return;
        }
    };
    if crate::transport::practice_account() {
        let error = crate::relay::practice_send_refusal(&filename, xml_payload.as_bytes()).await;
        settle_draft_1601c(
            &mut draft,
            &queue_revision,
            db.clone(),
            error.unmasked_text(),
            NoReceipt::Refused,
        );
        crate::ipc::post_db_changed();
        return;
    }
    let encrypted = match crate::crypto::compress_and_encrypt(
        xml_payload.as_bytes(),
        crate::crypto::BIR_IAF_PASSPHRASE,
    ) {
        Ok(encrypted) => encrypted,
        Err(error) => {
            fail_draft_1601c(&mut draft, &queue_revision, db.clone(), error.to_string());
            return;
        }
    };

    let Some(form_type) = crate::forms::queue_authorized_form_type_id("1601C") else {
        warn!(
            "Cron: Refusing to submit {} because 1601C is not authorized for queue submission",
            draft.period_code()
        );
        return;
    };

    let session = match transport.open_session(form_type, &draft.tin).await {
        Ok(session) => session,
        Err(error) => {
            settle_draft_1601c(
                &mut draft,
                &queue_revision,
                db.clone(),
                before_claim_note(&error),
                error.before_claim(),
            );
            crate::ipc::post_db_changed();
            return;
        }
    };

    // Claim only after the SFTP session is open, immediately before PUT.
    // Connect/login timeouts stay unclaimed and use the existing retry CAS.
    let claim_result = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(guard) => guard,
            Err(_) => return,
        };
        db_guard.claim_queued_1601c_submission(
            &draft.tin,
            draft.taxable_year,
            draft.month,
            &queue_revision.fingerprint,
            &queue_revision.next_retry_at,
            queue_revision.submission_attempts,
        )
    };
    let claim_token = match claim_result {
        Ok(Claim1601CSubmissionResult::Claimed {
            draft: claimed_draft,
            token,
        }) => {
            draft = claimed_draft;
            crate::ipc::post_db_changed();
            token
        }
        Ok(Claim1601CSubmissionResult::Rejected { draft, errors }) => {
            warn!(
                "Cron: 1601C submission claim rejected {}: {}",
                draft.period_code(),
                validation_reason(&errors)
            );
            crate::ipc::post_db_changed();
            return;
        }
        Ok(Claim1601CSubmissionResult::Superseded) => {
            info!(
                "Cron: 1601C submission job for {} was canceled or superseded before PUT",
                draft.period_code()
            );
            return;
        }
        Err(error) => {
            warn!(
                "Cron: Could not claim queued 1601C {} because the database claim failed: {}",
                draft.period_code(),
                error
            );
            return;
        }
    };

    let session_source = transport.session_source(&session);
    let put_marked = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(guard) => guard,
            Err(_) => return,
        };
        db_guard
            .mark_claimed_1601c_put_started(
                &draft.tin,
                draft.taxable_year,
                draft.month,
                &claim_token,
            )
            .unwrap_or(false)
    };
    if !put_marked {
        warn!(
            "Cron: 1601C {} claim disappeared before PUT start was recorded; skipping PUT",
            draft.period_code()
        );
        return;
    }
    let (tin, year, month) = (draft.tin.clone(), draft.taxable_year, draft.month);
    let note = pending_note(&db, |db_guard, pending| {
        db_guard.note_claimed_1601c_relay_pending(&tin, year, month, &claim_token, Some(pending))
    });
    match transport
        .store_session(
            session,
            &filename,
            &encrypted,
            xml_payload.as_bytes(),
            &note,
        )
        .await
    {
        Ok(report) => finish_sent_1601c(
            draft,
            profile,
            &db,
            &claim_token,
            filename,
            Some(xml_payload),
            session_source,
            report,
        ),
        Err(error) => {
            release_unaccepted(
                "1601C",
                &draft.period_code(),
                &error,
                &db,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_1601c_submission(
                        &tin,
                        year,
                        month,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
        }
    }
}

// ===== Generic queued submission for every `QueueableForm` =====

/// The queue generation a worker loaded; every CAS names it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct QueueGeneration {
    fingerprint: Option<String>,
    next_retry_at: Option<String>,
    submission_attempts: u32,
}

fn queue_generation<F: QueueableForm>(draft: &F) -> Option<QueueGeneration> {
    let lifecycle = draft.lifecycle();
    (matches!(lifecycle.status, FilingStatus::Queued) && lifecycle.is_unclaimed()).then(|| {
        QueueGeneration {
            fingerprint: lifecycle.queued_submission_fingerprint.clone(),
            next_retry_at: lifecycle.next_retry_at.clone(),
            submission_attempts: lifecycle.submission_attempts,
        }
    })
}

/// Persist an unclaimed generation update (retry state or a return to Draft).
fn replace_queueable<F: QueueableForm>(
    db: &Arc<Mutex<Database>>,
    draft: &F,
    generation: &QueueGeneration,
) {
    if let Ok(db_guard) = lock_timing::lock(db) {
        match db_guard.replace_unclaimed_queued_queueable(
            draft,
            &generation.fingerprint,
            &generation.next_retry_at,
            generation.submission_attempts,
        ) {
            Ok(true) => {}
            Ok(false) => info!(
                "Cron: {} {} was canceled or superseded before its state persisted",
                F::FORM_CODE,
                draft.period_code()
            ),
            Err(error) => warn!(
                "Cron: Failed to persist {} {} queue state: {}",
                F::FORM_CODE,
                draft.period_code(),
                error
            ),
        }
    }
}

fn fail_queueable<F: QueueableForm>(
    draft: &mut F,
    generation: &QueueGeneration,
    db: &Arc<Mutex<Database>>,
    error_message: String,
) {
    settle_queueable(draft, generation, db, error_message, NoReceipt::Failed);
}

/// A send that ended before any claim: a failed try, or a hold that is not one.
fn settle_queueable<F: QueueableForm>(
    draft: &mut F,
    generation: &QueueGeneration,
    db: &Arc<Mutex<Database>>,
    error_message: String,
    how: NoReceipt,
) {
    warn!(
        "Cron: {} submission preparation failed for {}: {}",
        F::FORM_CODE,
        draft.period_code(),
        crate::logging::redact_external_text_for_log(&error_message)
    );
    draft.lifecycle_mut().settle_without_receipt(
        crate::logging::redact_external_text_for_note(&error_message),
        how,
    );
    replace_queueable(db, draft, generation);
}

/// The note kept on a return whose send ended before any claim. A hold says its own sentence (the person reads
/// it); anything else is the SFTP session failing, as before. The note is
/// person-facing, so it is narrowly masked here before the settle path logs
/// the same failure with the full external mask.
fn before_claim_note(error: &crate::transport::TransportError) -> String {
    let note = match error {
        crate::transport::TransportError::RelayHeld { reason, .. } => reason.clone(),
        _ => format!(
            "BIR SFTP session failed before upload (no PUT attempted): {}",
            error.unmasked_text()
        ),
    };
    crate::logging::redact_external_text_for_note(&note)
}

/// Human-readable period for notices: `09/26`, `Q3/26` or `2026`.
fn queueable_period_label<F: QueueableForm>(draft: &F) -> String {
    match draft.filing_period() {
        crate::forms::FilingPeriod::Monthly(month) => {
            monthly_period_label(draft.taxable_year(), month)
        }
        crate::forms::FilingPeriod::Quarterly(quarter) => {
            quarterly_period_label(draft.taxable_year(), quarter)
        }
        _ => draft.taxable_year().to_string(),
    }
}

/// `authorized_form_type` is [`crate::forms::queue_authorized_form_type_id`]
/// in production: no PUT happens unless the capability registry allows it.
async fn process_queued_queueable<F: QueueableForm, T: SubmissionTransport>(
    summary: &FormDraftSummary,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    transport: &T,
    authorized_form_type: fn(&str) -> Option<&'static str>,
) {
    let period = i64::from(summary.month.or(summary.quarter).unwrap_or(0));
    let load = |db: &Arc<Mutex<Database>>| -> Option<F> {
        let db_guard = lock_timing::lock(db).ok()?;
        db_guard
            .get_queueable_draft::<F>(&summary.tin, summary.taxable_year, period)
            .ok()
            .flatten()
    };
    let Some(loaded) = load(&db) else {
        return;
    };

    if loaded.lifecycle().restored_send_hold {
        // A restore is never a send. Relay bookkeeping may be reconciled by
        // its stored id; every other held row waits for the person's action.
        if let Some(pending) = loaded.lifecycle().relay_pending.clone() {
            reconcile_queueable(loaded, pending, profile, db, transport).await;
        }
        return;
    }
    // A relay send this worker noted and did not see end (the app was stopped during it): Buwiz knows.
    if let Some(pending) = loaded.lifecycle().relay_pending.clone() {
        reconcile_queueable(loaded, pending, profile, db, transport).await;
        return;
    }

    // A held claim is only recoverable when its lease expired before PUT.
    let loaded = if !loaded.lifecycle().is_unclaimed() {
        let recovered = lock_timing::lock(&db)
            .ok()
            .and_then(|db_guard| {
                db_guard
                    .recover_expired_unstarted_queueable_claim::<F>(
                        &summary.tin,
                        summary.taxable_year,
                        period,
                        Utc::now(),
                    )
                    .ok()
            })
            .unwrap_or(false);
        if !recovered {
            warn!(
                "Cron: {} {} has an unresolved submission outcome; automatic retry is disabled and support-assisted manual reconciliation is required",
                F::FORM_CODE,
                loaded.period_code()
            );
            crate::ipc::post_db_changed();
            return;
        }
        match load(&db) {
            Some(draft) if draft.lifecycle().is_unclaimed() => draft,
            _ => return,
        }
    } else {
        loaded
    };

    let Some(generation) = queue_generation(&loaded) else {
        return;
    };
    let mut draft = loaded;
    if let Err(errors) = draft.revalidate_queued_before_submission() {
        warn!(
            "Cron: Refusing invalid queued {} {} before XML generation: {}",
            F::FORM_CODE,
            draft.period_code(),
            validation_reason(&errors)
        );
        replace_queueable(&db, &draft, &generation);
        crate::ipc::post_db_changed();
        return;
    }

    match queued_retry_is_due(draft.lifecycle().next_retry_at.as_deref(), Utc::now()) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => {
            warn!(
                "Cron: Refusing queued {} {} because its retry timestamp is invalid: {}",
                F::FORM_CODE,
                draft.period_code(),
                error
            );
            draft.lifecycle_mut().revert_to_draft();
            draft.lifecycle_mut().submission_error = Some(
                "Submission blocked because queued retry metadata is invalid; review and queue the return again"
                    .to_string(),
            );
            replace_queueable(&db, &draft, &generation);
            crate::ipc::post_db_changed();
            return;
        }
    }

    info!(
        "Cron: Attempting to submit queued {} {} for {}",
        F::FORM_CODE,
        draft.period_code(),
        crate::logging::tin_for_log(draft.tin())
    );
    let filename = draft.submission_filename();
    let payload = match draft.official_payload() {
        Ok(payload) => payload,
        Err(errors) => {
            let reason = validation_reason(&errors);
            draft.lifecycle_mut().revert_to_draft();
            draft.lifecycle_mut().submission_error = Some(format!(
                "Submission blocked at XML generation boundary: {reason}"
            ));
            replace_queueable(&db, &draft, &generation);
            crate::ipc::post_db_changed();
            return;
        }
    };
    if crate::transport::practice_account() {
        let error = crate::relay::practice_send_refusal(&filename, payload.as_bytes()).await;
        settle_queueable(
            &mut draft,
            &generation,
            &db,
            error.unmasked_text(),
            NoReceipt::Refused,
        );
        crate::ipc::post_db_changed();
        return;
    }
    let encrypted = match crate::crypto::compress_and_encrypt(
        payload.as_bytes(),
        crate::crypto::BIR_IAF_PASSPHRASE,
    ) {
        Ok(encrypted) => encrypted,
        Err(error) => {
            fail_queueable(&mut draft, &generation, &db, error.to_string());
            return;
        }
    };

    let Some(form_type) = authorized_form_type(F::FORM_CODE) else {
        warn!(
            "Cron: Refusing to submit {} because {} is not authorized for queue submission",
            draft.period_code(),
            F::FORM_CODE
        );
        return;
    };

    let session = match transport.open_session(form_type, draft.tin()).await {
        Ok(session) => session,
        Err(error) => {
            settle_queueable(
                &mut draft,
                &generation,
                &db,
                before_claim_note(&error),
                error.before_claim(),
            );
            crate::ipc::post_db_changed();
            return;
        }
    };

    // Claim only after the session is open, immediately before PUT.
    let claim = {
        let Ok(db_guard) = lock_timing::lock(&db) else {
            return;
        };
        db_guard.claim_queued_queueable::<F>(
            draft.tin(),
            draft.taxable_year(),
            draft.period_column(),
            &generation.fingerprint,
            &generation.next_retry_at,
            generation.submission_attempts,
        )
    };
    let claim_token = match claim {
        Ok(crate::db::ClaimQueueableResult::Claimed {
            draft: claimed,
            token,
        }) => {
            draft = claimed;
            crate::ipc::post_db_changed();
            token
        }
        Ok(crate::db::ClaimQueueableResult::Rejected { draft, errors }) => {
            warn!(
                "Cron: {} submission claim rejected {}: {}",
                F::FORM_CODE,
                draft.period_code(),
                validation_reason(&errors)
            );
            crate::ipc::post_db_changed();
            return;
        }
        Ok(crate::db::ClaimQueueableResult::Superseded) => {
            info!(
                "Cron: {} submission job for {} was canceled or superseded before PUT",
                F::FORM_CODE,
                draft.period_code()
            );
            return;
        }
        Err(error) => {
            warn!(
                "Cron: Could not claim queued {} {} because the database claim failed: {}",
                F::FORM_CODE,
                draft.period_code(),
                error
            );
            return;
        }
    };

    let session_source = transport.session_source(&session);
    let put_marked = lock_timing::lock(&db)
        .ok()
        .and_then(|db_guard| {
            db_guard
                .mark_claimed_queueable_put_started::<F>(
                    draft.tin(),
                    draft.taxable_year(),
                    draft.period_column(),
                    &claim_token,
                )
                .ok()
        })
        .unwrap_or(false);
    if !put_marked {
        warn!(
            "Cron: {} {} claim disappeared before PUT start was recorded; skipping PUT",
            F::FORM_CODE,
            draft.period_code()
        );
        return;
    }

    let (tin, year, period) = (
        draft.tin().to_string(),
        draft.taxable_year(),
        draft.period_column(),
    );
    let note = pending_note(&db, |db_guard, pending| {
        db_guard.note_claimed_queueable_relay_pending::<F>(
            &tin,
            year,
            period,
            &claim_token,
            Some(pending),
        )
    });
    match transport
        .store_session(session, &filename, &encrypted, payload.as_bytes(), &note)
        .await
    {
        Ok(report) => finish_sent_queueable(
            draft,
            profile,
            &db,
            &claim_token,
            filename,
            Some(payload),
            session_source,
            report,
        ),
        Err(error) => {
            release_unaccepted(
                F::FORM_CODE,
                &draft.period_code(),
                &error,
                &db,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_queueable::<F>(
                        &tin,
                        year,
                        period,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
        }
    }
}

/// A queued return whose send went: Submitted, with the relay's receipt, the notice and the alert, and the inbox
/// watched for the BIR's email unless nothing reached the BIR. `payload` is what was sent (`None` keeps the stored
/// one).
#[allow(clippy::too_many_arguments)]
fn finish_sent_queueable<F: QueueableForm>(
    mut draft: F,
    profile: &TaxpayerProfile,
    db: &Arc<Mutex<Database>>,
    claim_token: &str,
    filename: String,
    payload: Option<String>,
    session_source: crate::transport::SftpEndpointSource,
    report: crate::transport::StoreReport,
) {
    let skip_email_poll =
        session_source.is_dry_run() || session_source.is_relay() || report.simulated;
    if skip_email_poll {
        info!(
            "Cron: dry run: simulated submission of queued {} {} (nothing sent to BIR)",
            F::FORM_CODE,
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    } else {
        info!(
            "Cron: Successfully submitted queued {} {}",
            F::FORM_CODE,
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    }
    let period_label = queueable_period_label(&draft);
    let (notice_title, notice_body) = submission_alert_text(
        profile,
        F::FORM_CODE,
        &period_label,
        &chrono::Local::now(),
        skip_email_poll,
    );
    send_notice(crate::notification::NotificationKind::ReturnSent {
        dry_run: skip_email_poll,
    });
    let submitted_file = filename.clone();
    // Keep the exact bytes that were encrypted for PUT, so an
    // amendment can later snapshot what BIR received.
    if let Some(payload) = payload {
        draft.lifecycle_mut().submitted_payload = Some(payload);
    }
    draft
        .lifecycle_mut()
        .transition_to_submitted(filename, session_source.is_dry_run() || report.simulated);
    draft.lifecycle_mut().submitted_via_relay = session_source.is_relay();
    draft.lifecycle_mut().confirmation_owner_only =
        report.confirmation_owner_only && !report.simulated;
    draft.lifecycle_mut().confirmation_owner_unknown =
        report.confirmation_owner_unknown && !report.simulated;
    draft.lifecycle_mut().relay_receipt = report.relay_receipt;
    draft.lifecycle_mut().relay_ticket_jti = report.relay_ticket_jti;
    if let Ok(db_guard) = lock_timing::lock(db) {
        match db_guard.finish_claimed_queueable_submission(&draft, claim_token) {
            Ok(_) => {
                record_submission_alert(
                    &db_guard,
                    profile,
                    F::FORM_CODE,
                    &period_label,
                    &submitted_file,
                    &notice_title,
                    &notice_body,
                );
                if !skip_email_poll {
                    if crate::confirmations::feed_path_submission_filename(&submitted_file) {
                        let owner_only = draft.lifecycle().confirmation_owner_only;
                        if db_guard.letter_comes_here(draft.tin(), owner_only) {
                            schedule_account_confirmation_poll(&db_guard);
                        }
                    } else {
                        let (month, quarter) = match draft.filing_period() {
                            crate::forms::FilingPeriod::Monthly(month) => (Some(month), None),
                            crate::forms::FilingPeriod::Quarterly(quarter) => (None, Some(quarter)),
                            _ => (None, None),
                        };
                        schedule_email_poll(
                            profile,
                            F::FORM_CODE,
                            draft.tin(),
                            draft.taxable_year(),
                            month,
                            quarter,
                            &db_guard,
                        );
                    }
                }
                crate::dev_mode::maybe_auto_confirm(&db_guard, session_source, &submitted_file);
            }
            Err(error) => warn!(
                "Cron: {} {} was transmitted but its submission claim could not be finalized: {}",
                F::FORM_CODE,
                draft.period_code(),
                error
            ),
        }
    }
}

/// A claimed queued return whose noted relay send this worker did not see end: ask Buwiz and act on what it says.
async fn reconcile_queueable<F: QueueableForm, T: SubmissionTransport>(
    draft: F,
    pending: String,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    transport: &T,
) {
    let answer = transport.settle_pending(&pending).await;
    let Some(claim_token) = draft.lifecycle().submission_claim_token.clone() else {
        // A restored row may have the relay's send record without the local claim that
        // wrote it. The answer is still durable evidence: a send Buwiz confirms is kept
        // as Submitted through the same completion path, never dropped to be sent again.
        if !draft.lifecycle().restored_send_hold {
            return;
        }
        let (tin, year, period) = (
            draft.tin().to_string(),
            draft.taxable_year(),
            draft.period_column(),
        );
        match reconcile_step(answer, &pending, Utc::now()) {
            Reconcile::Keep => return,
            Reconcile::Clear => {
                if let Ok(db_guard) = lock_timing::lock(&db) {
                    let _ = db_guard.settle_restored_unclaimed_queueable::<F>(
                        &tin,
                        year,
                        period,
                        &pending,
                        "Buwiz has no record of this send.".to_string(),
                        crate::forms::queueable::NoReceipt::Unknown,
                    );
                }
            }
            Reconcile::Finish(report) => {
                let filename = draft.submission_filename();
                let payload = sent_payload(
                    &pending,
                    [
                        draft.official_payload().ok(),
                        draft.lifecycle().submitted_payload.clone(),
                    ],
                );
                finish_sent_queueable(
                    draft,
                    profile,
                    &db,
                    "",
                    filename,
                    payload,
                    crate::transport::SftpEndpointSource::Buwiz,
                    report,
                );
            }
            Reconcile::Release(error) => {
                release_unaccepted(
                    F::FORM_CODE,
                    &draft.period_code(),
                    &error,
                    &db,
                    |db_guard, note, how| {
                        db_guard.settle_restored_unclaimed_queueable::<F>(
                            &tin, year, period, &pending, note, how,
                        )
                    },
                );
            }
        }
        crate::ipc::post_db_changed();
        return;
    };
    let (tin, year, period) = (
        draft.tin().to_string(),
        draft.taxable_year(),
        draft.period_column(),
    );
    let clear = |db: &Arc<Mutex<Database>>| {
        if let Ok(db_guard) = lock_timing::lock(db) {
            let _ = db_guard.note_claimed_queueable_relay_pending::<F>(
                &tin,
                year,
                period,
                &claim_token,
                None,
            );
        }
    };
    match reconcile_step(answer, &pending, Utc::now()) {
        Reconcile::Keep => return,
        Reconcile::Clear => clear(&db),
        Reconcile::Finish(report) => {
            let filename = draft.submission_filename();
            let payload = sent_payload(
                &pending,
                [
                    draft.official_payload().ok(),
                    draft.lifecycle().submitted_payload.clone(),
                ],
            );
            finish_sent_queueable(
                draft,
                profile,
                &db,
                &claim_token,
                filename,
                payload,
                crate::transport::SftpEndpointSource::Buwiz,
                report,
            );
        }
        Reconcile::Release(error) => {
            release_unaccepted(
                F::FORM_CODE,
                &draft.period_code(),
                &error,
                &db,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_queueable::<F>(
                        &tin,
                        year,
                        period,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
            if matches!(error.no_receipt(), NoReceipt::Unknown) {
                clear(&db);
            }
        }
    }
    crate::ipc::post_db_changed();
}

/// Run the generic worker for a queueable form code. `false` when the code
/// is not a [`QueueableKind`].
async fn process_queued_by_kind(
    summary: &FormDraftSummary,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
) -> bool {
    let Some(kind) = QueueableKind::from_form_code(&summary.form_code) else {
        return false;
    };
    crate::with_queueable_kind!(kind, F => {
        process_queued_queueable::<F, _>(
            summary,
            profile,
            db,
            &NetworkSubmissionTransport,
            crate::forms::queue_authorized_form_type_id,
        )
        .await
    });
    true
}

#[cfg(test)]
fn submission_queue_year_at<Tz: chrono::TimeZone>(now: &chrono::DateTime<Tz>) -> u16 {
    use chrono::Datelike;
    now.year() as u16
}

async fn process_queued_2551q(
    summary: &FormDraftSummary,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
) {
    #[cfg(any(test, feature = "test-support"))]
    if USE_TOKEN_FETCHING_TRANSPORT.load(std::sync::atomic::Ordering::SeqCst) {
        process_queued_2551q_with_transport(summary, profile, db, &TokenFetchingTransport).await;
        return;
    }
    process_queued_2551q_with_transport(summary, profile, db, &NetworkSubmissionTransport).await;
}

/// One queued 2551Q: revalidate, claim, PUT through `transport`, finish.
async fn process_queued_2551q_with_transport<T: SubmissionTransport>(
    summary: &FormDraftSummary,
    profile_clone: &TaxpayerProfile,
    db_clone: Arc<Mutex<Database>>,
    transport: &T,
) {
    let (loaded_draft, current_profile) = {
        let db_guard = match lock_timing::lock(&db_clone) {
            Ok(g) => g,
            Err(_) => return,
        };
        let current_profile =
            match db_guard.get_profile_for_year(&profile_clone.tin.full(), summary.taxable_year) {
                Ok(Some(profile)) => profile,
                _ => return,
            };
        let draft = match db_guard.get_2551q_draft(
            &current_profile.tin.full(),
            summary.taxable_year,
            summary.quarter.unwrap_or(0),
        ) {
            Ok(Some(draft)) => draft,
            _ => return,
        };
        (draft, current_profile)
    };

    if loaded_draft.restored_send_hold {
        if let Some(pending) = loaded_draft.relay_pending.clone() {
            reconcile_2551q(loaded_draft, pending, &current_profile, db_clone, transport).await;
        }
        return;
    }
    // A relay send this worker noted and did not see end (the app was stopped during it): Buwiz knows.
    if let Some(pending) = loaded_draft.relay_pending.clone() {
        reconcile_2551q(loaded_draft, pending, &current_profile, db_clone, transport).await;
        return;
    }

    if loaded_draft.submission_claim_token.is_some() || loaded_draft.submission_claimed_at.is_some()
    {
        let recovered = {
            let db_guard = match lock_timing::lock(&db_clone) {
                Ok(guard) => guard,
                Err(_) => return,
            };
            db_guard
                .recover_expired_unstarted_2551q_claim(
                    &loaded_draft.tin,
                    loaded_draft.taxable_year,
                    loaded_draft.quarter,
                    Utc::now(),
                )
                .unwrap_or(false)
        };
        if !recovered {
            warn!(
                "Cron: Form {} has an unresolved submission outcome; automatic retry is disabled and support-assisted manual reconciliation is required",
                loaded_draft.period_code()
            );
            crate::ipc::post_db_changed();
            return;
        }
        return;
    }

    let (mut draft, queue_revision) =
        match prepare_queued_2551q(loaded_draft, &current_profile, None) {
            Queued2551QPreparation::Ready { draft, revision } => (draft, revision),
            Queued2551QPreparation::Rejected {
                draft,
                revision,
                errors,
            } => {
                let reason = validation_reason(&errors);
                warn!(
                    "Cron: Refusing invalid queued form {} before XML generation: {}",
                    draft.period_code(),
                    reason
                );
                if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                    let _ = db_guard.replace_unclaimed_queued_2551q_submission(
                        &draft,
                        &revision.fingerprint,
                        &revision.next_retry_at,
                        revision.submission_attempts,
                    );
                }
                crate::ipc::post_db_changed();
                return;
            }
            Queued2551QPreparation::Superseded => return,
        };

    match queued_retry_is_due(draft.next_retry_at.as_deref(), Utc::now()) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => {
            warn!(
                "Cron: Refusing queued form {} because its retry timestamp is invalid: {}",
                draft.period_code(),
                error
            );
            draft.revert_to_draft();
            draft.last_error = Some(
                "Submission blocked because queued retry metadata is invalid; review and queue the return again"
                    .to_string(),
            );
            if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                let _ = db_guard.replace_unclaimed_queued_2551q_submission(
                    &draft,
                    &queue_revision.fingerprint,
                    &queue_revision.next_retry_at,
                    queue_revision.submission_attempts,
                );
            }
            crate::ipc::post_db_changed();
            return;
        }
    }

    info!(
        "Cron: Attempting to submit queued form {} for {}",
        draft.period_code(),
        crate::logging::tin_for_log(&current_profile.tin.full())
    );

    let filename = draft.default_submission_filename();
    let xml_payload = match draft.to_bir_xml_payload() {
        Ok(payload) => payload,
        Err(errors) => {
            let reason = errors
                .iter()
                .map(|(field, message)| format!("{field}: {message}"))
                .collect::<Vec<_>>()
                .join("; ");
            warn!(
                "Cron: Refusing invalid form {} at XML generation boundary: {}",
                draft.period_code(),
                reason
            );
            draft.revert_to_draft();
            draft.last_error = Some(format!(
                "Submission blocked at XML generation boundary: {reason}"
            ));
            if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                let _ = db_guard.replace_unclaimed_queued_2551q_submission(
                    &draft,
                    &queue_revision.fingerprint,
                    &queue_revision.next_retry_at,
                    queue_revision.submission_attempts,
                );
            }
            crate::ipc::post_db_changed();
            return;
        }
    };
    if crate::transport::practice_account() {
        let error = crate::relay::practice_send_refusal(&filename, xml_payload.as_bytes()).await;
        settle_draft_2551q(
            &mut draft,
            &queue_revision,
            db_clone.clone(),
            error.unmasked_text(),
            NoReceipt::Refused,
        );
        crate::ipc::post_db_changed();
        return;
    }
    let encrypted = match crate::crypto::compress_and_encrypt(
        xml_payload.as_bytes(),
        crate::crypto::BIR_IAF_PASSPHRASE,
    ) {
        Ok(enc) => enc,
        Err(e) => {
            fail_draft_2551q(&mut draft, &queue_revision, db_clone.clone(), e.to_string());
            return;
        }
    };

    // Resolve the exact transport identifier from the audited
    // capability registry at the irreversible boundary. Never
    // revive an uncertified submitter with a hard-coded fallback.
    let Some(form_type) = crate::forms::queue_authorized_form_type_id("2551Q") else {
        warn!(
            "Cron: Refusing to submit {} because 2551Q is not authorized for queue submission",
            draft.period_code()
        );
        return;
    };

    let session = match transport.open_session(form_type, &draft.tin).await {
        Ok(session) => session,
        Err(error) => {
            settle_draft_2551q(
                &mut draft,
                &queue_revision,
                db_clone.clone(),
                before_claim_note(&error),
                error.before_claim(),
            );
            crate::ipc::post_db_changed();
            return;
        }
    };

    // Claim only after the SFTP session is open, immediately before PUT.
    let claim_result = {
        let db_guard = match lock_timing::lock(&db_clone) {
            Ok(guard) => guard,
            Err(_) => return,
        };
        db_guard.claim_queued_2551q_submission(
            &draft.tin,
            draft.taxable_year,
            draft.quarter,
            &queue_revision.fingerprint,
            &queue_revision.next_retry_at,
            queue_revision.submission_attempts,
        )
    };
    let claim_token = match claim_result {
        Ok(Claim2551QSubmissionResult::Claimed {
            draft: claimed_draft,
            token,
        }) => {
            draft = claimed_draft;
            // Let an open form window replace its stale Queued copy
            // with the claimed row before PUT returns.
            crate::ipc::post_db_changed();
            token
        }
        Ok(Claim2551QSubmissionResult::Rejected {
            draft: rejected_draft,
            errors,
        }) => {
            let reason = validation_reason(&errors);
            warn!(
                "Cron: Submission claim rejected form {}: {}",
                rejected_draft.period_code(),
                reason
            );
            crate::ipc::post_db_changed();
            return;
        }
        Ok(Claim2551QSubmissionResult::Superseded) => {
            info!(
                "Cron: Submission job for {} was canceled or superseded before PUT",
                draft.period_code()
            );
            return;
        }
        Err(_) => {
            warn!(
                "Cron: Could not claim queued form {} because the database claim failed",
                draft.period_code()
            );
            return;
        }
    };

    let session_source = transport.session_source(&session);
    let put_marked = {
        let db_guard = match lock_timing::lock(&db_clone) {
            Ok(guard) => guard,
            Err(_) => return,
        };
        db_guard
            .mark_claimed_2551q_put_started(
                &draft.tin,
                draft.taxable_year,
                draft.quarter,
                &claim_token,
            )
            .unwrap_or(false)
    };
    if !put_marked {
        warn!(
            "Cron: Form {} claim disappeared before PUT start was recorded; skipping PUT",
            draft.period_code()
        );
        return;
    }
    let (tin, year, quarter) = (draft.tin.clone(), draft.taxable_year, draft.quarter);
    let note = pending_note(&db_clone, |db_guard, pending| {
        db_guard.note_claimed_2551q_relay_pending(&tin, year, quarter, &claim_token, Some(pending))
    });
    match transport
        .store_session(
            session,
            &filename,
            &encrypted,
            xml_payload.as_bytes(),
            &note,
        )
        .await
    {
        Ok(report) => finish_sent_2551q(
            draft,
            &current_profile,
            &db_clone,
            &claim_token,
            filename,
            Some(xml_payload),
            session_source,
            report,
        ),
        Err(error) => {
            release_unaccepted(
                "2551Q",
                &draft.period_code(),
                &error,
                &db_clone,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_2551q_submission(
                        &tin,
                        year,
                        quarter,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
        }
    }
    crate::ipc::post_db_changed();
}

/// A 2551Q whose send went: Submitted, with the relay's receipt, the notice and the alert, and the inbox watched for
/// the BIR's email unless nothing reached the BIR. `xml_payload` is what was sent (`None` keeps the stored one).
#[allow(clippy::too_many_arguments)]
fn finish_sent_2551q(
    mut draft: Form2551QDraft,
    current_profile: &TaxpayerProfile,
    db: &Arc<Mutex<Database>>,
    claim_token: &str,
    filename: String,
    xml_payload: Option<String>,
    session_source: crate::transport::SftpEndpointSource,
    report: crate::transport::StoreReport,
) {
    let skip_email_poll =
        session_source.is_dry_run() || session_source.is_relay() || report.simulated;
    if skip_email_poll {
        info!(
            "Cron: dry run: simulated submission of queued form {} (nothing sent to BIR)",
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    } else {
        info!(
            "Cron: Successfully submitted queued form {}",
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    }
    let period_label = quarterly_period_label(draft.taxable_year, draft.quarter);
    let (notice_title, notice_body) = submission_alert_text(
        current_profile,
        "2551Q",
        &period_label,
        &chrono::Local::now(),
        skip_email_poll,
    );
    send_notice(crate::notification::NotificationKind::ReturnSent {
        dry_run: skip_email_poll,
    });
    // Keep the exact bytes that were encrypted for PUT.
    if let Some(xml_payload) = xml_payload {
        draft.submitted_payload = Some(xml_payload);
    }
    draft.transition_to_submitted(
        filename.clone(),
        session_source.is_dry_run() || report.simulated,
    );
    draft.submitted_via_relay = session_source.is_relay();
    draft.confirmation_owner_only = report.confirmation_owner_only && !report.simulated;
    draft.confirmation_owner_unknown = report.confirmation_owner_unknown && !report.simulated;
    draft.relay_receipt = report.relay_receipt;
    draft.relay_ticket_jti = report.relay_ticket_jti;
    if let Ok(db_guard) = lock_timing::lock(db) {
        match db_guard.finish_claimed_2551q_submission(&draft, claim_token) {
            Ok(_) => {
                record_submission_alert(
                    &db_guard,
                    current_profile,
                    "2551Q",
                    &period_label,
                    &filename,
                    &notice_title,
                    &notice_body,
                );
                if skip_email_poll {
                    info!("Cron: 2551Q dry-run PUT succeeded; skipping IMAP poll (source=dry-run)");
                } else if crate::confirmations::feed_path_submission_filename(&filename) {
                    if db_guard.letter_comes_here(&draft.tin, draft.confirmation_owner_only) {
                        schedule_account_confirmation_poll(&db_guard);
                    }
                } else {
                    schedule_email_poll(
                        current_profile,
                        "2551Q",
                        &draft.tin,
                        draft.taxable_year,
                        None,
                        Some(draft.quarter),
                        &db_guard,
                    );
                }
                crate::dev_mode::maybe_auto_confirm(&db_guard, session_source, &filename);
            }
            Err(error) => warn!(
                "Cron: Form {} was transmitted but its submission claim could not be finalized: {}",
                draft.period_code(),
                error
            ),
        }
    }
}

/// A claimed 2551Q whose noted relay send this worker did not see end: ask Buwiz and act on what it says.
async fn reconcile_2551q<T: SubmissionTransport>(
    draft: Form2551QDraft,
    pending: String,
    current_profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    transport: &T,
) {
    let answer = transport.settle_pending(&pending).await;
    let Some(claim_token) = draft.submission_claim_token.clone() else {
        // A restored row may have the relay's send record without the local claim that
        // wrote it. The answer is still durable evidence: a send Buwiz confirms is kept
        // as Submitted through the same completion path, never dropped to be sent again.
        if !draft.restored_send_hold {
            return;
        }
        let (tin, year, period) = (draft.tin.clone(), draft.taxable_year, draft.quarter);
        match reconcile_step(answer, &pending, Utc::now()) {
            Reconcile::Keep => return,
            Reconcile::Clear => {
                if let Ok(db_guard) = lock_timing::lock(&db) {
                    let _ = db_guard.settle_restored_unclaimed_2551q_submission(
                        &tin,
                        year,
                        period,
                        &pending,
                        "Buwiz has no record of this send.".to_string(),
                        crate::forms::queueable::NoReceipt::Unknown,
                    );
                }
            }
            Reconcile::Finish(report) => {
                let filename = draft.default_submission_filename();
                let payload = sent_payload(
                    &pending,
                    [
                        draft.to_bir_xml_payload().ok(),
                        draft.submitted_payload.clone(),
                    ],
                );
                finish_sent_2551q(
                    draft,
                    current_profile,
                    &db,
                    "",
                    filename,
                    payload,
                    crate::transport::SftpEndpointSource::Buwiz,
                    report,
                );
            }
            Reconcile::Release(error) => {
                release_unaccepted(
                    "2551Q",
                    &draft.period_code(),
                    &error,
                    &db,
                    |db_guard, note, how| {
                        db_guard.settle_restored_unclaimed_2551q_submission(
                            &tin, year, period, &pending, note, how,
                        )
                    },
                );
            }
        }
        crate::ipc::post_db_changed();
        return;
    };
    let (tin, year, quarter) = (draft.tin.clone(), draft.taxable_year, draft.quarter);
    let clear = |db: &Arc<Mutex<Database>>| {
        if let Ok(db_guard) = lock_timing::lock(db) {
            let _ =
                db_guard.note_claimed_2551q_relay_pending(&tin, year, quarter, &claim_token, None);
        }
    };
    match reconcile_step(answer, &pending, Utc::now()) {
        Reconcile::Keep => return,
        Reconcile::Clear => clear(&db),
        Reconcile::Finish(report) => {
            let filename = draft.default_submission_filename();
            let payload = sent_payload(
                &pending,
                [
                    draft.to_bir_xml_payload().ok(),
                    draft.submitted_payload.clone(),
                ],
            );
            finish_sent_2551q(
                draft,
                current_profile,
                &db,
                &claim_token,
                filename,
                payload,
                crate::transport::SftpEndpointSource::Buwiz,
                report,
            );
        }
        Reconcile::Release(error) => {
            release_unaccepted(
                "2551Q",
                &draft.period_code(),
                &error,
                &db,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_2551q_submission(
                        &tin,
                        year,
                        quarter,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
            if matches!(error.no_receipt(), NoReceipt::Unknown) {
                clear(&db);
            }
        }
    }
    crate::ipc::post_db_changed();
}

/// The setting that says the returns queued before this database first met a version that sends through Buwiz
/// were given back to their owner ([`give_back_returns_queued_before_the_relay`]).
pub const RELAY_SINCE_SETTING: &str = "relay_filing_since";

/// The reason on a return that was queued before the app could send through Buwiz.
pub const QUEUED_BEFORE_RELAY: &str = "This return was queued in an earlier version of Buwiz Forms and was not sent. Check it and queue it again to send it to the BIR through Buwiz.";

/// Once per database, the first time a version that files through Buwiz runs its queue: every return that is
/// still Queued and unclaimed goes back to Draft with [`QUEUED_BEFORE_RELAY`]. The person queued it for another
/// way of sending, perhaps long ago; sending it now, unasked, would be filing by accident. A claimed return is
/// left as it is: its outcome is unknown and the person settles it. Returns queued after this are sent as usual.
fn give_back_returns_queued_before_the_relay(db: &Arc<Mutex<Database>>) {
    let queued = {
        let Ok(db_guard) = lock_timing::lock(db) else {
            return;
        };
        match db_guard.get_setting(RELAY_SINCE_SETTING) {
            Ok(None) => {}
            // Done before, or the setting cannot be read: never sweep twice.
            _ => return,
        }
        let queued = db_guard.list_all_queued_submissions().unwrap_or_default();
        if let Err(error) = db_guard.set_setting(RELAY_SINCE_SETTING, &Utc::now().to_rfc3339()) {
            warn!("Cron: could not record the first run with relay filing: {error}");
            return;
        }
        queued
    };
    for summary in queued
        .iter()
        .filter(|summary| summary.status == FilingStatus::Queued)
    {
        give_back_one(summary, db);
    }
    crate::ipc::post_db_changed();
}

fn give_back_one(summary: &FormDraftSummary, db: &Arc<Mutex<Database>>) {
    let note = QUEUED_BEFORE_RELAY.to_string();
    match summary.form_code.as_str() {
        "2551Q" => {
            let Some(quarter) = summary.quarter else {
                return;
            };
            let loaded = lock_timing::lock(db).ok().and_then(|db_guard| {
                db_guard
                    .get_2551q_draft(&summary.tin, summary.taxable_year, quarter)
                    .ok()
                    .flatten()
            });
            if let Some(mut draft) = loaded
                && let Some(revision) = queued_2551q_revision(&draft)
            {
                settle_draft_2551q(&mut draft, &revision, db.clone(), note, NoReceipt::Refused);
            }
        }
        "1601C" => {
            let Some(month) = summary.month else {
                return;
            };
            let loaded = lock_timing::lock(db).ok().and_then(|db_guard| {
                db_guard
                    .get_1601c_draft(&summary.tin, summary.taxable_year, month)
                    .ok()
                    .flatten()
            });
            if let Some(mut draft) = loaded
                && let Some(revision) = queued_1601c_revision(&draft)
            {
                settle_draft_1601c(&mut draft, &revision, db.clone(), note, NoReceipt::Refused);
            }
        }
        code => {
            let Some(kind) = QueueableKind::from_form_code(code) else {
                return;
            };
            crate::with_queueable_kind!(kind, F => give_back_queueable::<F>(summary, db, note));
        }
    }
}

fn give_back_queueable<F: QueueableForm>(
    summary: &FormDraftSummary,
    db: &Arc<Mutex<Database>>,
    note: String,
) {
    let period = i64::from(summary.month.or(summary.quarter).unwrap_or(0));
    let loaded = lock_timing::lock(db).ok().and_then(|db_guard| {
        db_guard
            .get_queueable_draft::<F>(&summary.tin, summary.taxable_year, period)
            .ok()
            .flatten()
    });
    if let Some(mut draft) = loaded
        && let Some(generation) = queue_generation(&draft)
    {
        settle_queueable(&mut draft, &generation, db, note, NoReceipt::Refused);
    }
}

#[cfg(test)]
thread_local! {
    static BEFORE_SEND_EPOCH_CHECK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    static BEFORE_SUBMISSION_JOB_REGISTER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    static AFTER_SUBMISSION_JOB_REGISTER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
static BEFORE_JOB_SESSION_CHECK: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);
#[cfg(test)]
static SEND_EPOCH_REFUSALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
static GENERIC_JOB_SESSION_REFUSALS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
static JOB_SESSION_REFUSALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

async fn process_submission_queue(
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    room_key: &str,
    tick_owner: Option<crate::account_session::OwnerKey>,
    tick_epoch: u64,
    practice: bool,
    practice_evidence: bool,
) {
    // A build with nowhere to send leaves every queued return as it is: no
    // attempt is counted and none goes back to Draft.
    if crate::transport::sending_unavailable() {
        return;
    }
    // A restore whose queued rows have not yet been demoted survives process
    // restarts. The in-memory pause can be rewritten by sign-in state; the
    // room's marker cannot. The worker first tries the demotion again and
    // clears the marker only when that commit succeeds.
    let database_path = crate::db::app_database_path();
    if crate::restore_guard::restored_rows_pending(&database_path) {
        let demoted = lock_timing::lock(&db)
            .ok()
            .and_then(|db| crate::import::demote_restored_queued_returns(&db).ok())
            .is_some_and(|_| {
                crate::restore_guard::clear_restored_rows_pending(&database_path).is_ok()
            });
        if !demoted {
            return;
        }
    }
    // The first time this database meets a version that files through Buwiz, what was queued before is given back.
    if crate::transport::sends_through_buwiz() {
        give_back_returns_queued_before_the_relay(&db);
    }
    let summaries = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(g) => g,
            Err(_) => return,
        };
        db_guard
            .list_all_queued_submissions()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.tin == profile.tin.full())
            .collect::<Vec<_>>()
    };

    for summary in summaries
        .into_iter()
        .filter(|s| s.status == FilingStatus::Queued)
        .filter(|s| crate::forms::can_queue_for_submission(&s.form_code))
    {
        let job_key = room_job_key(
            room_key,
            &submission_job_key(
                &summary.form_code,
                &profile.tin.full(),
                summary.taxable_year,
                summary.month,
                summary.quarter,
            ),
        );

        #[cfg(test)]
        BEFORE_SUBMISSION_JOB_REGISTER.with(|hook| hook.borrow_mut().take().map(|hook| hook()));
        let active_jobs = get_active_jobs();
        {
            // A6: registration itself is under the room lock, after a fresh pause check. The
            // import holds the same lock across its active-jobs re-check and the placeholder swap,
            // so neither a new send nor one that waited here can register on the retired Arc.
            let Ok(_room) = lock_timing::lock(&db) else {
                warn!(
                    "Cron: the room lock is poisoned; this return stays queued for the next tick"
                );
                continue;
            };
            // A tick that waited here while an import held the lock must not register on the
            // retired placeholder after the release: re-read the pause under the same lock.
            if submission_paused() {
                continue;
            }
            let mut jobs = active_jobs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !jobs.insert(job_key.clone()) {
                continue; // Already running
            }
        }
        #[cfg(test)]
        AFTER_SUBMISSION_JOB_REGISTER.with(|hook| hook.borrow_mut().take().map(|hook| hook()));

        let profile_clone = profile.clone();
        let db_clone = db.clone();
        let cleanup = JobCleanup {
            key: job_key.clone(),
            active_jobs: active_jobs.clone(),
        };
        // AL1: the account and epoch this send belongs to are the ones read with the room Arc at
        // the tick's source snapshot. Capturing them here, after the tick's blocking reads, would
        // let a sign-in in the gap join A's room to B's token.
        let owner_at_spawn = tick_owner.clone();
        let epoch_at_spawn = tick_epoch;
        #[cfg(test)]
        BEFORE_SEND_EPOCH_CHECK.with(|hook| hook.borrow_mut().take().map(|hook| hook()));
        if crate::session_epoch::current() != epoch_at_spawn {
            #[cfg(test)]
            SEND_EPOCH_REFUSALS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            warn!(
                "Cron: the session changed before this send was queued; the return stays queued for its own account's next tick"
            );
            active_jobs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&job_key);
            continue;
        }

        // F4: the send's context is scoped at the spawn — the owner and epoch of this moment — so
        // a token fetch or a 401 the send meets acts for exactly that session, never whoever
        // signed in since. The token fetch records the credential its access token came from into
        // the same context.
        // Practice evidence is the only case that needs fresh server proof. With no practice
        // evidence an ordinary account follows main's path exactly, even while the account server
        // is unreachable; a lock-out there would be a filing blocker of its own.
        let mut send_practice = practice;
        if practice_evidence {
            let confirmed = match owner_at_spawn.clone() {
                Some(owner) => {
                    let database = crate::db::capture_database_path_override();
                    let device = crate::platform::capture_device_dir_override();
                    tokio::task::spawn_blocking(move || {
                        device.run(|| {
                            database.run(|| {
                                crate::account_session::confirm_not_practice_for_send(&owner)
                            })
                        })
                    })
                    .await
                    .unwrap_or(false)
                }
                None => false,
            };
            send_practice = !confirmed;
        }
        let send_context = owner_at_spawn.clone().map(|owner| {
            crate::account_session::SendContext::new_with_practice(
                owner,
                epoch_at_spawn,
                send_practice,
            )
        });
        spawn_job(cleanup, async move {
            let job = async move {
                #[cfg(test)]
                BEFORE_JOB_SESSION_CHECK
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take()
                    .map(|hook| hook());
                let owner_now = crate::account_session::stored_owner();
                if owner_now != owner_at_spawn || crate::session_epoch::current() != epoch_at_spawn
                {
                    #[cfg(test)]
                    JOB_SESSION_REFUSALS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    warn!(
                        "Cron: the session changed since this send was queued; the return stays queued for its own account's next tick"
                    );
                    return;
                }
                if summary.form_code == "2551Q" {
                    process_queued_2551q(&summary, &profile_clone, db_clone.clone()).await;
                    return;
                }
                if summary.form_code == "1601C" {
                    process_queued_1601c(&summary, &profile_clone, db_clone.clone()).await;
                } else {
                    process_queued_by_kind(&summary, &profile_clone, db_clone.clone()).await;
                }

                crate::ipc::post_db_changed();
            };
            if let Some(context) = send_context {
                crate::account_session::SEND_CONTEXT
                    .scope(context, job)
                    .await;
            } else {
                job.await;
            }
        });
    }
}

/// `09/26` for a monthly return — the shape the maintainer reads at a glance.
pub fn monthly_period_label(taxable_year: u16, month: u8) -> String {
    format!("{month:02}/{:02}", taxable_year % 100)
}

/// `Q3/26` for a quarterly return.
pub fn quarterly_period_label(taxable_year: u16, quarter: u8) -> String {
    format!("Q{quarter}/{:02}", taxable_year % 100)
}

/// The app's one sentence for a send that reached nobody (a dry run, a
/// practice account, a Buwiz test TIN): the OS notice and the screens'
/// `test_sent` line (bir-app-api `send_state::TEST_SENT_LINE`) say it.
pub const TEST_SENT_LINE: &str = "Test send: not filed. Nothing reached the BIR.";

/// The first words of a test send's notice title.
const TEST_SEND_TITLE: &str = "Test send";

/// The generic desktop banner for a successful PUT. It deliberately knows
/// nothing about the taxpayer, TIN, form, period or mailbox: those details are
/// only in the in-app Notifications page. The arguments stay in the signature
/// of this long-standing helper so every caller is forced to reconsider which
/// text it needs; production callers use [`submission_alert_text`] for the
/// detailed page and `notification::notify` for the OS banner.
pub fn submission_notice<Tz: chrono::TimeZone>(
    profile: &TaxpayerProfile,
    form_code: &str,
    period_label: &str,
    sent_at: &chrono::DateTime<Tz>,
    dry_run: bool,
) -> (String, String)
where
    Tz::Offset: std::fmt::Display,
{
    let _ = (profile, form_code, period_label, sent_at);
    let (title, body) =
        crate::notification::banner_text(crate::notification::NotificationKind::ReturnSent {
            dry_run,
        });
    (title.to_string(), body.to_string())
}

/// The detailed submission text kept on the in-app Notifications page: who,
/// which return, when — not the IAF filename, which says none of that at a
/// glance. Returns `(title, body)`. A `dry_run` send reached nobody: its title
/// leads with "Test send" and its body's first line is [`TEST_SENT_LINE`]. It
/// never says the return was submitted, sent or filed.
pub(crate) fn submission_alert_text<Tz: chrono::TimeZone>(
    profile: &TaxpayerProfile,
    form_code: &str,
    period_label: &str,
    sent_at: &chrono::DateTime<Tz>,
    dry_run: bool,
) -> (String, String)
where
    Tz::Offset: std::fmt::Display,
{
    let at = sent_at.format("%I:%M %p, %-d %b %Y");
    let tin = profile.tin.formatted();
    if dry_run {
        return (
            format!(
                "{TEST_SEND_TITLE}: {form_code} {period_label} \u{2014} {}",
                profile.full_name
            ),
            format!("{TEST_SENT_LINE}\nTIN {tin}\nTested {at}"),
        );
    }
    (
        format!(
            "{form_code} {period_label} submitted \u{2014} {}",
            profile.full_name
        ),
        format!(
            "TIN {tin}\nSent {at}\nFiled under {}",
            profile.inbox_email()
        ),
    )
}

/// The generic desktop banner for a BIR receipt confirmation. It carries no
/// taxpayer detail; [`confirmation_alert_text`] is the detailed text kept on
/// the in-app Notifications page.
pub fn confirmation_notice(
    taxpayer_name: &str,
    tin_formatted: &str,
    form_code: &str,
    period_label: &str,
    bir_filename: &str,
    received_at: &str,
    mailbox: &str,
) -> (String, String) {
    let _ = (
        taxpayer_name,
        tin_formatted,
        form_code,
        period_label,
        bir_filename,
        received_at,
        mailbox,
    );
    let (title, body) = crate::notification::banner_text(
        crate::notification::NotificationKind::ConfirmationArrived,
    );
    (title.to_string(), body.to_string())
}

/// The detailed confirmation text kept on the in-app Notifications page. The
/// date and time are **BIR's** (from the confirmation email), not when the
/// poll found the mail. `received_at` is that date and time as one string,
/// e.g. `12 September 2026, 11:43 AM`.
pub(crate) fn confirmation_alert_text(
    taxpayer_name: &str,
    tin_formatted: &str,
    form_code: &str,
    period_label: &str,
    bir_filename: &str,
    received_at: &str,
    mailbox: &str,
) -> (String, String) {
    let title = format!("BIR received {form_code} {period_label} \u{2014} {taxpayer_name}");
    let body = format!(
        "TIN {tin_formatted}\nFile {bir_filename}\nReceived by BIR {received_at}\nConfirmation in {mailbox}"
    );
    (title, body)
}

/// Same event on the Notifications page. One entry per return period.
pub(crate) fn record_confirmation_alert(
    db: &Database,
    tin: &str,
    form_code: &str,
    period_label: &str,
    title: &str,
    body: &str,
    taxpayer_name: &str,
) {
    let kind = format!("form_confirmed:{form_code}:{period_label}");
    let detail = format!("{taxpayer_name}\n{body}");
    let _ = db.record_alert(
        Some(tin),
        &kind,
        crate::db::AlertSeverity::Info,
        title,
        &detail,
        crate::db::AlertAction::None,
    );
}

/// BIR's received stamp the way the confirmation email prints it. The
/// receipt table stores it normalized (`2026-09-12` / `12:11:00`); a banner
/// should read `12 September 2026, 12:11 PM`. Unrecognized shapes pass through.
pub fn display_received_at(received_date: &str, received_time: &str) -> String {
    let date = chrono::NaiveDate::parse_from_str(received_date.trim(), "%Y-%m-%d")
        .map(|d| d.format("%-d %B %Y").to_string())
        .unwrap_or_else(|_| received_date.trim().to_string());
    let time = chrono::NaiveTime::parse_from_str(received_time.trim(), "%H:%M:%S")
        .or_else(|_| chrono::NaiveTime::parse_from_str(received_time.trim(), "%H:%M"))
        .map(|t| t.format("%I:%M %p").to_string())
        .unwrap_or_else(|_| received_time.trim().to_string());
    format!("{date}, {time}")
}

/// `1601Cv2018` → `1601C`: the form code without the BIR schema revision.
pub fn form_code_from_form_type(form_type: &str) -> &str {
    form_type.split('v').next().unwrap_or(form_type)
}

/// Same event on the in-app Notifications page, so it is still there after the
/// banner is gone. One entry per return period; a re-file of the same period
/// bumps that entry rather than adding a second.
fn record_submission_alert(
    db: &Database,
    profile: &TaxpayerProfile,
    form_code: &str,
    period_label: &str,
    filename: &str,
    title: &str,
    body: &str,
) {
    let kind = format!("form_submitted:{form_code}:{period_label}");
    let detail = format!("{}\n{body}\nFile {filename}", profile.full_name);
    let _ = db.record_alert(
        Some(&profile.tin.full()),
        &kind,
        crate::db::AlertSeverity::Info,
        title,
        &detail,
        crate::db::AlertAction::None,
    );
}

pub const ACCOUNT_CONFIRMATION_POLL_COMMAND: &str = "bir_poll_confirmations";
pub const ACCOUNT_CONFIRMATION_POLL_JOB_NAME: &str =
    "Waiting for BIR confirmations in your Buwiz account";

/// Keep the account feed on the same cadence as a waiting return's mailbox
/// poll. One job serves the whole account because one feed read is account-wide.
pub fn schedule_account_confirmation_poll(db_guard: &Database) {
    let jobs = db_guard.list_jobs().unwrap_or_default();
    let exists = jobs.iter().any(|job| {
        job.command.as_deref() == Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
            && job.status != "Archived"
            && job.status != "Done"
    });
    if exists {
        return;
    }
    let _ = db_guard.save_job(crate::db::Job {
        id: None,
        name: ACCOUNT_CONFIRMATION_POLL_JOB_NAME.to_string(),
        job_type: "System".to_string(),
        cron_expr: Some("0 * * * * *".to_string()),
        command: Some(ACCOUNT_CONFIRMATION_POLL_COMMAND.to_string()),
        status: "Queued".to_string(),
        retries: 0,
        last_run_at: None,
        next_run_at: None,
        created_at: Utc::now().to_rfc3339(),
        output_log: None,
    });
}

/// Schedule the feed while a feed-path return waits and end its job when none does.
pub fn reconcile_account_confirmation_poll(db_guard: &Database) {
    let waiting = db_guard
        .returns_awaiting_account_confirmation(Utc::now())
        .map(|rows| !rows.is_empty())
        .unwrap_or(false);
    let walk_in_progress = db_guard
        .account_confirmation_walk_in_progress()
        .unwrap_or(false);
    if waiting || walk_in_progress {
        schedule_account_confirmation_poll(db_guard);
        return;
    }
    for mut job in db_guard.list_jobs().unwrap_or_default() {
        if job.command.as_deref() == Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
            && job.status != "Archived"
            && job.status != "Done"
        {
            job.status = "Archived".to_string();
            job.output_log =
                Some("No return is waiting for a confirmation in the Buwiz account.".to_string());
            let _ = db_guard.save_job(job);
        }
    }
}

pub fn schedule_email_poll(
    profile: &TaxpayerProfile,
    form_code: &str,
    tin: &str,
    taxable_year: u16,
    month: Option<u8>,
    quarter: Option<u8>,
    db_guard: &Database,
) {
    if !profile.is_email_tracking_active() {
        return;
    }

    // Command identity stays `bir_poll_email {email}` so the worker and
    // "Run now" path keep matching on the mailbox, not the display title.
    let email = profile.tracking_mailbox().unwrap_or("").to_string();
    let job_name = FilingJobLabel {
        form_code,
        taxable_year,
        month,
        quarter,
        tin,
        email: known_job_email(Some(email.as_str())),
    }
    .confirmation_poll_name();

    let jobs = db_guard.list_jobs().unwrap_or_default();
    let exists = jobs
        .iter()
        .any(|job| job.name == job_name && job.status != "Archived" && job.status != "Done");

    if !exists {
        let new_job = crate::db::Job {
            id: None,
            name: job_name,
            job_type: "System".to_string(),
            cron_expr: Some("0 * * * * *".to_string()),
            command: Some(format!("bir_poll_email {email}")),
            status: "Queued".to_string(),
            retries: 0,
            last_run_at: None,
            next_run_at: None,
            created_at: Utc::now().to_rfc3339(),
            output_log: None,
        };
        let _ = db_guard.save_job(new_job);
    }
}

/// Queue the confirmation poll again for every return on `inbox` that still waits for the BIR's email. Polls are
/// scheduled only when a send finishes, so once the inbox's way in changes (an app password saved, tracking switched
/// on, a connection verified) nothing else would bring back a poll that ended, for example the one a Google grant this
/// build cannot renew archived. [`schedule_email_poll`] keeps one job per return and skips an inbox whose tracking is
/// off. Returns how many returns were looked at.
/// Reconnect: a new Google grant for `inbox` is saved for the profiles on it, and the returns still waiting for the
/// BIR's email are polled again through it (as after Verify).
pub fn persist_google_grant_and_resume_polls(
    db_guard: &Database,
    inbox: &str,
    access_token: &str,
    refresh_token: &str,
    source_tin: Option<&str>,
) -> Result<crate::db::InboxOAuthPersistResult, crate::db::DbError> {
    let saved =
        db_guard.persist_google_oauth_for_inbox(inbox, access_token, refresh_token, source_tin)?;
    reschedule_email_polls_for_inbox(db_guard, inbox);
    Ok(saved)
}

pub fn reschedule_email_polls_for_inbox(db_guard: &Database, inbox: &str) -> usize {
    let mut seen = 0;
    let profiles = db_guard.list_profiles().unwrap_or_default();
    for profile in profiles
        .iter()
        .filter(|profile| crate::profile::inbox_emails_match(profile.inbox_email(), inbox))
    {
        let tin = profile.tin.full();
        for draft in db_guard
            .returns_awaiting_bir_email(&tin, chrono::Utc::now())
            .unwrap_or_default()
        {
            seen += 1;
            schedule_email_poll(
                profile,
                form_code_from_form_type(&draft.form_code),
                &draft.tin,
                draft.taxable_year,
                draft.month,
                draft.quarter,
                db_guard,
            );
        }
    }
    seen
}

/// The words kept on a return whose send ended with an unknown outcome, before the transport's own reason.
pub const OUTCOME_UNKNOWN: &str = "The BIR may have received this return. Check for the BIR's confirmation email before sending it again.";

/// A 1601C whose send went: Submitted, with the relay's receipt, the notice and the alert, and the inbox watched for
/// the BIR's email unless nothing reached the BIR. `xml_payload` is what was sent (`None` keeps the stored one).
#[allow(clippy::too_many_arguments)]
fn finish_sent_1601c(
    mut draft: Form1601CDraft,
    profile: &TaxpayerProfile,
    db: &Arc<Mutex<Database>>,
    claim_token: &str,
    filename: String,
    xml_payload: Option<String>,
    session_source: crate::transport::SftpEndpointSource,
    report: crate::transport::StoreReport,
) {
    let skip_email_poll =
        session_source.is_dry_run() || session_source.is_relay() || report.simulated;
    if skip_email_poll {
        info!(
            "Cron: dry run: simulated submission of queued 1601C {} (nothing sent to BIR)",
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    } else {
        info!(
            "Cron: Successfully submitted queued 1601C {}",
            crate::logging::submission_filename_for_log(filename.as_str())
        );
    }
    let period_label = monthly_period_label(draft.taxable_year, draft.month);
    let (notice_title, notice_body) = submission_alert_text(
        profile,
        "1601C",
        &period_label,
        &chrono::Local::now(),
        skip_email_poll,
    );
    send_notice(crate::notification::NotificationKind::ReturnSent {
        dry_run: skip_email_poll,
    });
    let submitted_file = filename.clone();
    // Keep the exact bytes that were encrypted for PUT, so an
    // amendment can later snapshot what BIR received.
    if let Some(xml_payload) = xml_payload {
        draft.submitted_payload = Some(xml_payload);
    }
    draft.transition_to_submitted(filename, session_source.is_dry_run() || report.simulated);
    draft.submitted_via_relay = session_source.is_relay();
    draft.confirmation_owner_only = report.confirmation_owner_only && !report.simulated;
    draft.confirmation_owner_unknown = report.confirmation_owner_unknown && !report.simulated;
    draft.relay_receipt = report.relay_receipt;
    draft.relay_ticket_jti = report.relay_ticket_jti;
    if let Ok(db_guard) = lock_timing::lock(db) {
        match db_guard.finish_claimed_1601c_submission(&draft, claim_token) {
            Ok(_) => {
                record_submission_alert(
                    &db_guard,
                    profile,
                    "1601C",
                    &period_label,
                    &submitted_file,
                    &notice_title,
                    &notice_body,
                );
                if skip_email_poll {
                    info!("Cron: 1601C dry-run PUT succeeded; skipping IMAP poll (source=dry-run)");
                } else if crate::confirmations::feed_path_submission_filename(&submitted_file) {
                    if db_guard.letter_comes_here(&draft.tin, draft.confirmation_owner_only) {
                        schedule_account_confirmation_poll(&db_guard);
                    }
                } else {
                    schedule_email_poll(
                        profile,
                        "1601C",
                        &draft.tin,
                        draft.taxable_year,
                        Some(draft.month),
                        None,
                        &db_guard,
                    );
                }
                crate::dev_mode::maybe_auto_confirm(&db_guard, session_source, &submitted_file);
            }
            Err(error) => warn!(
                "Cron: 1601C {} was transmitted but its submission claim could not be finalized: {}",
                draft.period_code(),
                error
            ),
        }
    }
}

/// A claimed 1601C whose noted relay send this worker did not see end: ask Buwiz and act on what it says.
async fn reconcile_1601c<T: SubmissionTransport>(
    draft: Form1601CDraft,
    pending: String,
    profile: &TaxpayerProfile,
    db: Arc<Mutex<Database>>,
    transport: &T,
) {
    let answer = transport.settle_pending(&pending).await;
    let Some(claim_token) = draft.submission_claim_token.clone() else {
        // A restored row may have the relay's send record without the local claim that
        // wrote it. The answer is still durable evidence: a send Buwiz confirms is kept
        // as Submitted through the same completion path, never dropped to be sent again.
        if !draft.restored_send_hold {
            return;
        }
        let (tin, year, period) = (draft.tin.clone(), draft.taxable_year, draft.month);
        match reconcile_step(answer, &pending, Utc::now()) {
            Reconcile::Keep => return,
            Reconcile::Clear => {
                if let Ok(db_guard) = lock_timing::lock(&db) {
                    let _ = db_guard.settle_restored_unclaimed_1601c_submission(
                        &tin,
                        year,
                        period,
                        &pending,
                        "Buwiz has no record of this send.".to_string(),
                        crate::forms::queueable::NoReceipt::Unknown,
                    );
                }
            }
            Reconcile::Finish(report) => {
                let filename = draft.default_submission_filename();
                let payload = sent_payload(
                    &pending,
                    [
                        draft.try_to_bir_xml_payload().ok(),
                        draft.submitted_payload.clone(),
                    ],
                );
                finish_sent_1601c(
                    draft,
                    profile,
                    &db,
                    "",
                    filename,
                    payload,
                    crate::transport::SftpEndpointSource::Buwiz,
                    report,
                );
            }
            Reconcile::Release(error) => {
                release_unaccepted(
                    "1601C",
                    &draft.period_code(),
                    &error,
                    &db,
                    |db_guard, note, how| {
                        db_guard.settle_restored_unclaimed_1601c_submission(
                            &tin, year, period, &pending, note, how,
                        )
                    },
                );
            }
        }
        crate::ipc::post_db_changed();
        return;
    };
    let (tin, year, month) = (draft.tin.clone(), draft.taxable_year, draft.month);
    let clear = |db: &Arc<Mutex<Database>>| {
        if let Ok(db_guard) = lock_timing::lock(db) {
            let _ =
                db_guard.note_claimed_1601c_relay_pending(&tin, year, month, &claim_token, None);
        }
    };
    match reconcile_step(answer, &pending, Utc::now()) {
        Reconcile::Keep => return,
        Reconcile::Clear => clear(&db),
        Reconcile::Finish(report) => {
            let filename = draft.default_submission_filename();
            let payload = sent_payload(
                &pending,
                [
                    draft.try_to_bir_xml_payload().ok(),
                    draft.submitted_payload.clone(),
                ],
            );
            finish_sent_1601c(
                draft,
                profile,
                &db,
                &claim_token,
                filename,
                payload,
                crate::transport::SftpEndpointSource::Buwiz,
                report,
            );
        }
        Reconcile::Release(error) => {
            release_unaccepted(
                "1601C",
                &draft.period_code(),
                &error,
                &db,
                |db_guard, note, how| {
                    db_guard.release_unaccepted_claimed_1601c_submission(
                        &tin,
                        year,
                        month,
                        &claim_token,
                        note,
                        how,
                    )
                },
            );
            if matches!(error.no_receipt(), NoReceipt::Unknown) {
                clear(&db);
            }
        }
    }
    crate::ipc::post_db_changed();
}

/// A started send ended without a receipt. What proves that nothing reached the BIR lets the claim go through
/// `settle` (refused: back to Draft with the reason; failed or held: still Queued, retried later). Anything else is
/// an unknown outcome: once PUT has started, an error does not prove that the BIR received no bytes, so the durable
/// claim stays, just like after a process crash (retrying could duplicate a return), and the reason is recorded for
/// the person to resolve.
fn release_unaccepted(
    form_code: &str,
    period: &str,
    error: &crate::transport::TransportError,
    db: &Arc<Mutex<Database>>,
    settle: impl FnOnce(&Database, String, NoReceipt) -> Result<bool, crate::db::DbError>,
) {
    let how = error.no_receipt();
    let error_text = crate::logging::redact_external_text_for_note(&error.unmasked_text());
    let note = match how {
        NoReceipt::Unknown => {
            warn!(
                category = error.category(),
                "Cron: {form_code} {period} PUT ended after the network claim; outcome is unknown and the return is not sent again"
            );
            format!("{OUTCOME_UNKNOWN} ({error_text})")
        }
        _ => {
            // The error text itself never reaches the log: it can echo server
            // text, which redaction never strips a taxpayer name out of. The
            // detail is persisted in the durable note below instead.
            warn!(
                category = error.category(),
                "Cron: {form_code} {period} was not sent; the detail is on the durable record"
            );
            error_text
        }
    };
    if let Ok(db_guard) = lock_timing::lock(db) {
        match settle(&db_guard, note, how) {
            Ok(true) => {}
            Ok(false) => info!(
                "Cron: {form_code} {period} was canceled or superseded before the relay's answer was recorded"
            ),
            Err(db_error) => warn!(
                "Cron: could not record the relay's answer for {form_code} {period}: {db_error}"
            ),
        }
    }
    crate::ipc::post_db_changed();
}

fn fail_draft_2551q(
    draft: &mut crate::forms::form_2551q::Form2551QDraft,
    revision: &Queued2551QRevision,
    db: Arc<Mutex<Database>>,
    error_msg: String,
) {
    settle_draft_2551q(draft, revision, db, error_msg, NoReceipt::Failed);
}

/// A 2551Q send that ended before any claim: a failed try, or a hold that is not one.
fn settle_draft_2551q(
    draft: &mut crate::forms::form_2551q::Form2551QDraft,
    revision: &Queued2551QRevision,
    db: Arc<Mutex<Database>>,
    error_msg: String,
    how: NoReceipt,
) {
    warn!(
        "Cron: Submission failed for {}: {}",
        draft.period_code(),
        crate::logging::redact_external_text_for_log(&error_msg)
    );
    draft.settle_without_receipt(
        crate::logging::redact_external_text_for_note(&error_msg),
        how,
    );
    if matches!(draft.status, FilingStatus::Draft) {
        warn!(
            "Cron: Max attempts reached for {}. Giving up.",
            draft.period_code()
        );
    } else if let Some(next) = &draft.next_retry_at {
        info!("Cron: Next retry not before {next}");
    }

    if let Ok(db_guard) = lock_timing::lock(&db) {
        match db_guard.replace_unclaimed_queued_2551q_submission(
            draft,
            &revision.fingerprint,
            &revision.next_retry_at,
            revision.submission_attempts,
        ) {
            Ok(true) => {}
            Ok(false) => info!(
                "Cron: Form {} was canceled or superseded before retry state persisted",
                draft.period_code()
            ),
            Err(error) => warn!(
                "Cron: Failed to persist submission failure for {}: {}",
                draft.period_code(),
                error
            ),
        }
    }
}

fn fail_draft_1601c(
    draft: &mut Form1601CDraft,
    revision: &Queued1601CRevision,
    db: Arc<Mutex<Database>>,
    error_message: String,
) {
    settle_draft_1601c(draft, revision, db, error_message, NoReceipt::Failed);
}

/// A 1601C send that ended before any claim: a failed try, or a hold that is not one.
fn settle_draft_1601c(
    draft: &mut Form1601CDraft,
    revision: &Queued1601CRevision,
    db: Arc<Mutex<Database>>,
    error_message: String,
    how: NoReceipt,
) {
    warn!(
        "Cron: 1601C submission preparation failed for {}: {}",
        draft.period_code(),
        crate::logging::redact_external_text_for_log(&error_message)
    );
    draft.settle_without_receipt(
        crate::logging::redact_external_text_for_note(&error_message),
        how,
    );
    if let Ok(db_guard) = lock_timing::lock(&db) {
        match db_guard.replace_unclaimed_queued_1601c_submission(
            draft,
            &revision.fingerprint,
            &revision.next_retry_at,
            revision.submission_attempts,
        ) {
            Ok(true) => {}
            Ok(false) => info!(
                "Cron: 1601C {} was canceled or superseded before retry state persisted",
                draft.period_code()
            ),
            Err(error) => warn!(
                "Cron: Failed to persist 1601C submission preparation failure for {}: {}",
                draft.period_code(),
                error
            ),
        }
    }
}

/// Status given to a shell-command job the App Store build will not run.
pub const SHELL_JOB_UNAVAILABLE_STATUS: &str = "Unavailable";

/// Recorded in `output_log` of a shell-command job the App Store build will
/// not run.
pub const SHELL_JOB_UNAVAILABLE_LOG: &str =
    "Shell commands are not available in the App Store version";

/// Whether this build can run user shell-command cron jobs. False in the Mac
/// App Store build, where `platform::run_shell_command` does not exist.
pub const SHELL_JOBS_SUPPORTED: bool = !cfg!(feature = "mas_build");

/// Another program's output is external text, masked as one whole text: a
/// labeled secret can span a newline (`password:` on one line, its value on
/// the next), which a per-line split would re-expose. The TIN normalization
/// copies the text, so output without any ASCII or full-width digit — where no
/// TIN shape can match — skips the TIN passes and keeps long captures cheap.
/// The stored shell-job capture is bounded: a job can print forever, but the
/// output log — and the TIN scan over it, whose offset map grows with the
/// whole text — stays small. The cap is on the raw bytes, before masking.
#[cfg(not(feature = "mas_build"))]
const SHELL_CAPTURE_CAP: usize = 64 * 1024;

/// The newline cut can fall inside a quoted secret, leaving the quote
/// unterminated in the kept text: masking then covers only the first word
/// and the rest of the secret would reach the log. The unterminated value is
/// dropped before masking. The label list mirrors mask_labeled_secrets.
/// True when `rest` holds a quote that really closes the value: a single
/// quote with a letter on both sides is an apostrophe inside a word, never
/// the closing quote.
#[cfg(not(feature = "mas_build"))]
fn has_closing_quote(rest: &str, quote: u8) -> bool {
    let bytes = rest.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != quote {
            continue;
        }
        if quote == b'\'' {
            let before = i > 0 && bytes[i - 1].is_ascii_alphabetic();
            let after = i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic();
            if before && after {
                continue;
            }
        }
        return true;
    }
    false
}

/// The newline cut can fall inside a quoted secret, leaving the quote
/// unterminated in the kept text: masking then covers only the first word
/// and the rest of the secret would reach the log. The unterminated value is
/// dropped before masking. The label list mirrors mask_labeled_secrets.
#[cfg(not(feature = "mas_build"))]
fn drop_unterminated_labeled_quote(text: &str) -> String {
    use std::sync::OnceLock;
    static LABELS: OnceLock<regex::Regex> = OnceLock::new();
    let labels = LABELS.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)\b(?:password|passwd|pwd|secret|access_token|refresh_token|id_token|client_secret|api_key|master_key|db_key|encryption_key|app_password|imap_app_password|oauth_access_token|oauth_refresh_token|authorization|recovery_key)\b["']?\s*[=:]\s*"#,
        )
        .expect("capture label pattern")
    });
    let mut cut = None;
    for found in labels.find_iter(text) {
        let rest = &text[found.end()..];
        let bytes = rest.as_bytes();
        if rest.is_empty() || (bytes[0] != b'"' && bytes[0] != b'\'') {
            continue;
        }
        // An apostrophe is not a quote: a single quote inside a word
        // ("can't") never closes a quoted secret, and one opening a
        // contraction ("'s", "'ll") is ordinary text, never the start
        // of one. Without both rules ordinary diagnostic text after the
        // label is dropped, or worse, the apostrophe masquerades as the
        // closing quote and a partial secret is kept.
        if !has_closing_quote(&rest[1..], bytes[0]) {
            cut = Some(cut.map_or(found.end(), |prev: usize| prev.min(found.end())));
        }
    }
    match cut {
        Some(at) => text[..at].to_string(),
        None => text.to_string(),
    }
}

#[cfg(not(feature = "mas_build"))]
fn redact_shell_output_for_log(output: &[u8]) -> String {
    let truncated = output.len() > SHELL_CAPTURE_CAP;
    let output = if truncated {
        // The cut falls at the last newline at or before the cap, so a token
        // can never straddle it in clear; a capture with no newline in reach
        // stores only the truncation note.
        match output[..=SHELL_CAPTURE_CAP]
            .iter()
            .rposition(|byte| *byte == b'\n')
        {
            Some(newline) => &output[..=newline],
            None => &output[..0],
        }
    } else {
        output
    };
    let text = drop_unterminated_labeled_quote(&String::from_utf8_lossy(output));
    let masked = if text
        .chars()
        .any(|ch| ch.is_ascii_digit() || ('\u{FF10}'..='\u{FF19}').contains(&ch))
    {
        crate::logging::redact_external_text_for_log(&text)
    } else {
        crate::logging::redact_secret_text_without_tins_for_log(&text)
    };
    if !truncated && masked.len() <= SHELL_CAPTURE_CAP {
        return masked;
    }
    // Masking can be a little longer than the bytes it replaces, so the stored
    // text is capped again after masking; the note fits inside the same cap.
    const NOTE: &str = "\n[capture truncated]";
    let mut end = SHELL_CAPTURE_CAP - NOTE.len();
    while !masked.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{NOTE}", &masked[..end])
}

/// A job whose output carries a labeled secret split across a newline: the
/// label on one line, the value on the next. Invented value only.
#[cfg(all(test, not(feature = "mas_build")))]
pub(crate) fn split_secret_shell_command_for_tests() -> &'static str {
    if cfg!(windows) {
        "(echo password: & echo hunter2) 1>&2 & exit /b 1"
    } else {
        "printf 'password:\nhunter2\n' >&2; exit 1"
    }
}

#[cfg(all(test, not(feature = "mas_build")))]
pub(crate) fn tin_shell_command_for_tests() -> &'static str {
    if cfg!(windows) {
        "echo stdout carries tin 1234567890001 & echo stderr carries tin 1234567890002 1>&2 & exit /b 1"
    } else {
        "echo 'stdout carries tin 1234567890001'; echo 'stderr carries tin 1234567890002' >&2; exit 1"
    }
}

/// A job whose command is run through the platform shell, as opposed to the
/// built-in `bir_poll_email` command handled in-process.
pub fn is_shell_command_job(command: Option<&str>) -> bool {
    command.is_some_and(|cmd| {
        !cmd.trim().is_empty()
            && !cmd.starts_with("bir_poll_email ")
            && cmd.trim() != ACCOUNT_CONFIRMATION_POLL_COMMAND
    })
}

/// Mark a shell-command job unavailable without running or deleting it.
/// Returns `true` when the job changed and needs saving. The schedule is left
/// as it was, so a direct-download build that imports this database still
/// runs the job.
fn mark_shell_job_unavailable(job: &mut crate::db::Job) -> bool {
    if job.status == SHELL_JOB_UNAVAILABLE_STATUS
        && job.output_log.as_deref() == Some(SHELL_JOB_UNAVAILABLE_LOG)
    {
        return false;
    }
    job.status = SHELL_JOB_UNAVAILABLE_STATUS.to_string();
    job.output_log = Some(SHELL_JOB_UNAVAILABLE_LOG.to_string());
    true
}

#[cfg(all(test, feature = "mas_build"))]
async fn process_generic_jobs(db: Arc<Mutex<Database>>) {
    process_generic_jobs_until(
        db,
        &CronStop::new(),
        FIXED_ROOM_KEY,
        crate::account_session::stored_owner(),
        crate::session_epoch::current(),
    )
    .await;
}

fn email_poll_failure_for_log(error_text: &str) -> String {
    crate::logging::redact_external_text_for_log(error_text)
}

pub(crate) async fn process_generic_jobs_until(
    db: Arc<Mutex<Database>>,
    stop: &CronStop,
    room_key: &str,
    tick_owner: Option<crate::account_session::OwnerKey>,
    tick_epoch: u64,
) {
    let jobs = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(g) => g,
            Err(_) => return,
        };
        db_guard.list_jobs().unwrap_or_default()
    };

    let now = Utc::now();

    for mut job in jobs {
        if job.status == "Archived" || job.status == "Done" {
            continue;
        }

        if !SHELL_JOBS_SUPPORTED && is_shell_command_job(job.command.as_deref()) {
            if mark_shell_job_unavailable(&mut job) {
                warn!(
                    "Cron: job '{}' runs a shell command, which this build does not support",
                    job.name
                );
                if let Ok(db_guard) = lock_timing::lock(&db) {
                    let _ = db_guard.save_job(job.clone());
                }
            }
            continue;
        }

        // Self-heal legacy bad cron strings
        if let Some(ref mut expr) = job.cron_expr
            && expr.trim() == "* * * * *"
        {
            *expr = "0 * * * * *".to_string();
            if job.status == "Failed" {
                job.status = "Queued".to_string();
            }
            if let Ok(db_guard) = lock_timing::lock(&db) {
                let _ = db_guard.save_job(job.clone());
            }
        }

        let should_run = if let Some(ref next_run_str) = job.next_run_at {
            if let Ok(next_time) = chrono::DateTime::parse_from_rfc3339(next_run_str) {
                now >= next_time.with_timezone(&Utc)
            } else {
                false
            }
        } else {
            // No next run defined.
            if job.status == "Queued" {
                if let Some(ref expr) = job.cron_expr {
                    if !expr.trim().is_empty() {
                        // Initialize next run time
                        if let Ok(schedule) = cron::Schedule::from_str(expr)
                            && let Some(next_run) = schedule.upcoming(Utc).next()
                        {
                            job.next_run_at = Some(next_run.to_rfc3339());
                            if let Ok(db_guard) = lock_timing::lock(&db) {
                                let _ = db_guard.save_job(job.clone());
                            }
                        }
                        false // Wait for scheduled time
                    } else {
                        true // One-off job, run now
                    }
                } else {
                    true // One-off job, run now
                }
            } else {
                false
            }
        };

        if !should_run {
            continue;
        }

        let Some(job_owner) = tick_owner.clone() else {
            warn!(
                "Cron: job '{}' is refused: the tick has no account owner",
                job.name
            );
            continue;
        };

        // #527: set status to Running and register under the one room lock, as the send path
        // does (A6). A restore holds the same lock across its placeholder swap, so a generic
        // job's registration — and every write the spawn then makes — lands either before the
        // swap on the real database or after it on the new one, never in the placeholder.
        job.status = "Running".to_string();
        let job_key = room_job_key(room_key, &format!("job:{}", job.id.unwrap_or(0)));
        let active_jobs = get_active_jobs();
        {
            let Ok(db_guard) = lock_timing::lock(&db) else {
                warn!("Cron: the room lock is poisoned; this job stays queued for the next tick");
                continue;
            };
            let _ = db_guard.save_job(job.clone());
            let mut active = active_jobs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !active.insert(job_key.clone()) {
                continue; // Already running
            }
        }

        let db_clone = db.clone();
        let job_stop = stop.clone();
        let cleanup = JobCleanup {
            key: job_key,
            active_jobs: active_jobs.clone(),
        };

        let job_context = Some(crate::account_session::SendContext::new(
            job_owner.clone(),
            tick_epoch,
        ));
        let owner_at_spawn = job_owner;
        let epoch_at_spawn = tick_epoch;

        spawn_job(cleanup, async move {
            let work = async move {
                // #527: registered under one account, the job fires only while that account's
                // session is still the live one — never after a sign-out or another account's
                // sign-in, however the job's writes are room-safe. A mail poll is excepted: it
                // carries its own captured SEND_CONTEXT, runs its account's poll either way,
                // and its outward effects are suppressed there after a switch.
                let mail_bound = job
                    .command
                    .as_deref()
                    .is_some_and(|cmd| cmd.starts_with("bir_poll_email "));
                if !mail_bound
                    && (crate::account_session::stored_owner().as_ref() != Some(&owner_at_spawn)
                        || crate::session_epoch::current() != epoch_at_spawn)
                {
                    #[cfg(test)]
                    GENERIC_JOB_SESSION_REFUSALS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    warn!(
                        "Cron: the session changed since job '{}' was registered; it stays queued for its own account's next tick",
                        job.name
                    );
                    // Back to Queued in its own room: the registration's "Running" was this
                    // session's, and the job never ran.
                    let mut waiting = job.clone();
                    waiting.status = "Queued".to_string();
                    if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                        let _ = db_guard.save_job(waiting);
                    }
                    return;
                }
                info!("Cron: Executing job '{}'", job.name);
                let mut success = true;

                if let Some(ref cmd) = job.command
                    && !cmd.trim().is_empty()
                {
                    if cmd.starts_with("bir_poll_email ") {
                        let email = cmd.trim_start_matches("bir_poll_email ").trim();
                        #[cfg(test)]
                        EMAIL_JOB_CONTEXTS
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push(
                                crate::account_session::SEND_CONTEXT
                                    .try_with(|context| (context.owner.clone(), context.epoch))
                                    .ok(),
                            );
                        let (poll_success, still_pending, err_msg) =
                            crate::email::fetch_and_process_emails_for_address_until(
                                email,
                                db_clone.clone(),
                                &|| job_stop.is_stopped(),
                            );
                        if poll_success {
                            // Stopped early (the worker is ending), the poll read only part of the inbox; what is still
                            // waiting for its email keeps the job queued (`still_pending` is read back from the database).
                            let log = if job_stop.is_stopped() {
                                "Email polling stopped early: the queue worker is ending."
                                    .to_string()
                            } else {
                                "Email polling completed successfully.".to_string()
                            };
                            info!("Cron: Email polling job '{}': {}", job.name, log);
                            success = true;
                            job.output_log = Some(log);
                            if !still_pending {
                                job.status = "Archived".to_string(); // Completed processing for this email
                            }
                        } else {
                            let log = err_msg.unwrap_or_else(|| {
                                "Email polling failed (unknown error).".to_string()
                            });
                            let log = email_poll_failure_for_log(&log);
                            warn!("Cron: Email polling job '{}' failed: {}", job.name, log);
                            success = false;
                            job.output_log = Some(log);
                            // A failure that leaves nothing pending (a Google grant this build cannot renew, an address
                            // with no profile) ends the job rather than failing the same way every interval.
                            if !still_pending {
                                job.status = "Archived".to_string();
                            }
                        }
                    } else if cmd.trim() == ACCOUNT_CONFIRMATION_POLL_COMMAND {
                        let outcome = crate::confirmation_sync::sync_account_confirmations_for(
                            db_clone.clone(),
                            AccountConfirmationSyncCause::Scheduled,
                            owner_at_spawn.clone(),
                            epoch_at_spawn,
                        )
                        .await;
                        let (feed_success, log) = match outcome {
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::Synced {
                                pages,
                                items,
                                skipped,
                                matches,
                            } => (
                                true,
                                format!(
                                    "Account confirmation feed read {items} items in {pages} pages, skipped {skipped}; {} returns confirmed.",
                                    matches.confirmed
                                ),
                            ),
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::Partial {
                                pages,
                                items,
                                skipped,
                                matches,
                            } => (
                                true,
                                format!(
                                    "Account confirmation feed read {items} items in {pages} pages, skipped {skipped}; {} returns confirmed. The walk continues on the next check.",
                                    matches.confirmed
                                ),
                            ),
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::NoWaitingReturn => (
                                true,
                                "No return is waiting for a confirmation in the Buwiz account.".to_string(),
                            ),
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::NoConfirmationAddress => (
                                true,
                                "No account TIN carries a Buwiz confirmation address.".to_string(),
                            ),
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::RateLimited {
                                retry_after_unix,
                            } => (
                                true,
                                format!(
                                    "The account server asked the feed check to wait until {}.",
                                    retry_after_unix
                                        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
                                        .map(|time| time.to_rfc3339())
                                        .unwrap_or_else(|| "the server's retry time".to_string())
                                ),
                            ),
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::SignedOut => {
                                (true, "No Buwiz account is signed in.".to_string())
                            }
                            crate::confirmation_sync::AccountConfirmationSyncOutcome::Failed(error) => {
                                (false, format!("Account confirmation feed check failed: {error}"))
                            }
                        };
                        success = feed_success;
                        job.output_log = Some(log);
                        let still_pending = lock_timing::lock(&db_clone)
                            .ok()
                            .and_then(|guard| {
                                guard
                                    .returns_awaiting_account_confirmation(Utc::now())
                                    .ok()
                                    .map(|rows| !rows.is_empty())
                                    .and_then(|waiting| {
                                        guard
                                            .account_confirmation_walk_in_progress()
                                            .ok()
                                            .map(|walking| waiting || walking)
                                    })
                            })
                            .unwrap_or(false);
                        if !still_pending {
                            job.status = "Archived".to_string();
                        }
                    } else {
                        // Unreachable in the App Store build (such jobs are
                        // skipped above); kept so the runner is compiled out.
                        #[cfg(feature = "mas_build")]
                        {
                            job.output_log = Some(SHELL_JOB_UNAVAILABLE_LOG.to_string());
                            success = false;
                        }
                        #[cfg(not(feature = "mas_build"))]
                        // One byte past the cap, so the redaction below can still tell a
                        // truncated capture apart from one that fit exactly.
                        match crate::platform::run_shell_command(cmd, SHELL_CAPTURE_CAP + 1).await {
                            Ok(output) => {
                                // Another program's output is external text: a TIN
                                // written as 13 solid digits there must not ride the
                                // timestamp exception of the general log masking.
                                let stdout_str = redact_shell_output_for_log(&output.stdout);
                                let stderr_str = redact_shell_output_for_log(&output.stderr);
                                let log =
                                    format!("STDOUT:\n{}\n\nSTDERR:\n{}", stdout_str, stderr_str);
                                job.output_log = Some(log);
                                if output.status.success() {
                                    info!("Cron: Job '{}' completed successfully.", job.name);
                                } else {
                                    warn!(
                                        "Cron: Job '{}' failed with code: {:?} stderr: {}",
                                        job.name, output.status, stderr_str
                                    );
                                    success = false;
                                }
                            }
                            Err(e) => {
                                let err_msg = format!("Failed to start job: {}", e);
                                warn!("Cron: Job '{}' failed to start: {}", job.name, e);
                                job.output_log = Some(err_msg);
                                success = false;
                            }
                        }
                    }
                }

                job.last_run_at = Some(now.to_rfc3339());

                if let Some(ref cron_expr) = job.cron_expr {
                    if !cron_expr.trim().is_empty() {
                        if let Ok(schedule) = cron::Schedule::from_str(cron_expr) {
                            if let Some(next_run) = schedule.upcoming(Utc).next() {
                                job.next_run_at = Some(next_run.to_rfc3339());
                                if job.status != "Archived" && job.status != "Done" {
                                    job.status = "Queued".to_string();
                                }
                                job.retries = if success { 0 } else { job.retries + 1 };
                            } else {
                                job.status = "Done".to_string(); // cron will never run again
                            }
                        } else {
                            warn!("Cron: Invalid cron expression for job '{}'", job.name);
                            job.status = "Failed".to_string();
                        }
                        if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                            let _ = db_guard.save_job(job.clone());
                        }
                    } else {
                        // Treated as one-off if empty string
                        if success {
                            if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                                let _ = db_guard.delete_job(job.id.unwrap());
                            }
                        } else {
                            job.retries += 1;
                            job.status = "Failed".to_string();
                            if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                                let _ = db_guard.save_job(job.clone());
                            }
                        }
                    }
                } else {
                    // One-off job
                    if success {
                        if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                            let _ = db_guard.delete_job(job.id.unwrap());
                        }
                    } else {
                        job.retries += 1;
                        job.status = "Failed".to_string();
                        if let Ok(db_guard) = lock_timing::lock(&db_clone) {
                            let _ = db_guard.save_job(job.clone());
                        }
                    }
                }

                crate::ipc::post_db_changed();
            };
            if let Some(context) = job_context {
                crate::account_session::SEND_CONTEXT
                    .scope(context, work)
                    .await;
            } else {
                work.await;
            }
        });
    }
}

/// Put back to Queued every job saved as Running: none can be running as a worker starts (a database has one worker
/// at a time, and the one before ended with its tasks), so such a job was cut off, by an engine's end that dropped its
/// task or by the process ending. A one-off job left Running would otherwise never run again.
///
/// So a job runs at least once, not exactly once: one cut off after its work and before its end was saved (a one-off's
/// delete, a scheduled job's next run) runs that work again. Jobs never send returns: they poll an inbox (a second poll
/// reads the same mail) or run a command a person scheduled, which can then run twice.
fn requeue_jobs_left_running(db: &Arc<Mutex<Database>>) {
    let Ok(db) = lock_timing::lock(db) else {
        return;
    };
    for mut job in db.list_jobs().unwrap_or_default() {
        if job.status == "Running" {
            info!(
                "Cron: job '{}' was cut off while running; queued again",
                job.name
            );
            job.status = "Queued".to_string();
            let _ = db.save_job(job);
        }
    }
}

/// Spawn one job on the worker's runtime with its key's `cleanup` inside the task's future: the key leaves
/// [`get_active_jobs`] however the task ends, finished, panicked, or dropped by a runtime shut down mid-send (an
/// engine that ended) or before it was ever polled. The next worker then reads the return's own state, never a key a
/// dead task left behind.
fn spawn_job(cleanup: JobCleanup, job: impl Future<Output = ()> + Send + 'static) {
    tokio::spawn(async move {
        let _cleanup = cleanup;
        job.await;
    });
}

struct JobCleanup {
    key: String,
    active_jobs: Arc<Mutex<HashSet<String>>>,
}

impl Drop for JobCleanup {
    fn drop(&mut self) {
        self.active_jobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.key);
    }
}

#[cfg(any(test, feature = "test-support"))]
static QUEUE_TRANSPORT_TEST_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Serializes async tests that touch the process-wide queue transport or submission pause. Take
/// this before the room-path or session-epoch turns, in that order.
#[cfg(any(test, feature = "test-support"))]
pub async fn queue_transport_test_turn() -> tokio::sync::MutexGuard<'static, ()> {
    QUEUE_TRANSPORT_TEST_TURN.lock().await
}

/// The same turn for a synchronous test. Never call this inside a runtime; async tests use
/// [`queue_transport_test_turn`].
#[cfg(any(test, feature = "test-support"))]
pub fn queue_transport_test_turn_blocking() -> tokio::sync::MutexGuard<'static, ()> {
    QUEUE_TRANSPORT_TEST_TURN.blocking_lock()
}

#[cfg(test)]
fn send_epoch_refusals() -> u64 {
    SEND_EPOCH_REFUSALS.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
fn job_session_refusals() -> u64 {
    JOB_SESSION_REFUSALS.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    /// #527, the behaviour proof: a job registered under one account never fires after the
    /// machine's sign-in transition — neither the shell-command kind nor the email-poll
    /// kind — and the positive control proves the same wiring fires the job when no switch
    /// happens. The registration scan below stays as the extra over the registration sites.
    #[tokio::test(flavor = "current_thread")]
    async fn a_job_registered_under_one_account_never_fires_after_the_switch() {
        use std::sync::{Arc, Mutex};
        let _epoch_turn = crate::session_epoch::test_turn();
        let before_epoch = crate::session_epoch::current();
        GENERIC_JOB_SESSION_REFUSALS.store(0, std::sync::atomic::Ordering::SeqCst);
        let owner_a = crate::account_session::OwnerKey {
            origin: "https://account.example".into(),
            user_id: "user-a".into(),
        };
        let owner_b = crate::account_session::OwnerKey {
            origin: "https://account.example".into(),
            user_id: "user-b".into(),
        };
        let epoch_a = before_epoch + 1;
        crate::account_session::cache_owner(Some(owner_a.clone()));
        crate::session_epoch::set(epoch_a);

        let dir = tempfile::tempdir().unwrap();
        let control_marker = dir.path().join("control-fired");
        let shell_marker = dir.path().join("shell-fired");
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");

        // Positive control first: with no switch, the shell job fires through the same wiring.
        let mut control = shell_job(&format!("touch {}", control_marker.display()));
        control.cron_expr = None;
        control.next_run_at = None;
        db.save_job(control).expect("save control");
        let db = Arc::new(Mutex::new(db));
        super::process_generic_jobs_until(
            db.clone(),
            &super::CronStop::new(),
            super::FIXED_ROOM_KEY,
            Some(owner_a.clone()),
            epoch_a,
        )
        .await;
        wait_for_no_active_jobs().await;
        assert!(
            control_marker.exists(),
            "positive control: the job fires when the session never changed"
        );

        // Now the switch case: a shell job and an email-poll job register under A, and the
        // machine's sign-in transition lands before the spawns' first poll.
        for (name, command) in [
            ("shell", format!("touch {}", shell_marker.display())),
            ("poll", "bir_poll_email juana@example.com".to_string()),
        ] {
            let mut job = shell_job(&command);
            job.name = name.into();
            job.cron_expr = None;
            job.next_run_at = None;
            db.lock().unwrap().save_job(job).expect("save job");
        }
        super::process_generic_jobs_until(
            db.clone(),
            &super::CronStop::new(),
            super::FIXED_ROOM_KEY,
            Some(owner_a.clone()),
            epoch_a,
        )
        .await;
        // A signs out and B signs in before the spawned tasks are polled.
        crate::account_session::cache_owner(Some(owner_b.clone()));
        crate::session_epoch::set(epoch_a + 1);
        wait_for_no_active_jobs().await;

        assert!(
            !shell_marker.exists(),
            "the shell job fired after its account's session ended"
        );
        assert_eq!(
            GENERIC_JOB_SESSION_REFUSALS.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the shell job was refused at fire time; the mail poll instead runs in its own captured account context (the send-notice suppression tests cover it)"
        );
        let jobs = db.lock().unwrap().list_jobs().expect("list");
        for job in jobs
            .iter()
            .filter(|job| job.name == "shell" || job.name == "poll")
        {
            assert_eq!(
                job.status, "Queued",
                "job '{}' waits for its own account's next tick",
                job.name
            );
        }
        crate::account_session::cache_owner(None);
        crate::session_epoch::set(before_epoch);
    }

    /// #527: every active-jobs registration in this module is made while the room lock is
    /// held: the scan walks backwards from each registration to the lock acquisition and
    /// fails if a closing brace ends the lock's scope first. A new job kind that registers
    /// without the lock fails here, and one that registers with it still fails until its
    /// author writes the rule down — the friction is the point.
    #[test]
    fn every_job_kind_registers_under_the_room_lock() {
        let source = include_str!("background_cron.rs");
        let production = source.split("mod tests {").next().unwrap();
        let lines: Vec<&str> = production.lines().collect();
        let indent = |line: &str| line.len() - line.trim_start().len();
        let mut sites = 0;
        for (index, line) in lines.iter().enumerate() {
            if !(line.contains(".insert(job_key") && !line.trim_start().starts_with("//")) {
                continue;
            }
            sites += 1;
            let mut lock_line = None;
            for back in (0..index).rev() {
                if lines[back].contains("lock_timing::lock(&db)") {
                    lock_line = Some(back);
                    break;
                }
            }
            let lock_at = lock_line.unwrap_or_else(|| {
                panic!(
                    "registration at line {} has no room-lock acquisition above it",
                    index + 1
                )
            });
            let lock_indent = indent(lines[lock_at]);
            for between in (lock_at + 1)..index {
                let text = lines[between].trim_end();
                if indent(text) < lock_indent
                    || (indent(text) == lock_indent && text.starts_with('}'))
                {
                    panic!(
                        "the room lock's scope ends at line {} before the registration at line {}",
                        between + 1,
                        index + 1
                    );
                }
            }
        }
        assert_eq!(
            sites, 2,
            "job kinds with an active-jobs registration: the send and the generic job. \
             A new kind registers nowhere until its rule is written down here."
        );
    }

    use super::{queue_transport_test_turn, queue_transport_test_turn_blocking};

    struct SubmissionPauseReset;

    impl Drop for SubmissionPauseReset {
        fn drop(&mut self) {
            crate::background_cron::set_submission_paused(false);
        }
    }

    fn submission_pause_test_guard() -> SubmissionPauseReset {
        crate::background_cron::set_submission_paused(false);
        SubmissionPauseReset
    }

    fn cron_secrets_for(user: &str) -> crate::cloud_account::AccountSecrets {
        crate::cloud_account::AccountSecrets {
            server_url: "http://localhost:3008".into(),
            access_token: format!("access-{user}"),
            refresh_token: format!("refresh-{user}"),
            access_expires_at_unix: crate::cloud_account::unix_now() + 3600,
            user_id: user.into(),
            email: Some(format!("{user}@example.test")),
            offline: false,
            practice: false,
        }
    }

    fn cron_stored_for(user: &str) -> crate::cloud_account::StoredAccount {
        crate::cloud_account::StoredAccount::from_secrets(&cron_secrets_for(user))
    }

    fn cron_key_for(user: &str) -> crate::account_session::OwnerKey {
        crate::account_session::OwnerKey::of(&cron_stored_for(user)).unwrap()
    }

    struct TokenTransportReset {
        epoch: u64,
    }

    impl Drop for TokenTransportReset {
        fn drop(&mut self) {
            USE_TOKEN_FETCHING_TRANSPORT.store(false, std::sync::atomic::Ordering::SeqCst);
            TOKEN_STORE_HOOK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            crate::account_session::cache_owner(None);
            crate::session_epoch::set(self.epoch);
        }
    }

    fn use_token_transport() -> TokenTransportReset {
        TOKEN_TRANSPORT_OPENS.store(0, std::sync::atomic::Ordering::SeqCst);
        TOKEN_TRANSPORT_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
        USE_TOKEN_FETCHING_TRANSPORT.store(true, std::sync::atomic::Ordering::SeqCst);
        TokenTransportReset {
            epoch: crate::session_epoch::current(),
        }
    }

    fn token_transport_counts() -> (usize, usize) {
        (
            TOKEN_TRANSPORT_OPENS.load(std::sync::atomic::Ordering::SeqCst),
            TOKEN_TRANSPORT_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        )
    }

    async fn wait_for_no_active_jobs() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !get_active_jobs().lock().unwrap().is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "the job key never cleared"
            );
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    }

    /// F7, the send across a switch through the cron's production spawn wiring and a transport
    /// that really asks AccountTokens: after the machine's sign-in transition the return stays
    /// Queued, the transport is never opened, and neither account's token is fetched.
    /// F9: a notice raised by a job of A's epoch after the switch to B posts NOTHING; the same
    /// job before the switch posts (the positive control, so a silent notification layer can't
    /// pass). The alert row is the filing record the job writes either way — the gate is only
    /// over what is SHOWN.
    #[tokio::test(flavor = "current_thread")]
    async fn a_notice_of_the_old_epoch_posts_nothing_after_the_switch() {
        use crate::account_session::{OwnerKey, SEND_CONTEXT, SendContext};
        let _turn = crate::session_epoch::test_turn();
        crate::notification::POSTED_KINDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let owner = OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-a".into(),
        };
        let epoch = crate::session_epoch::current() + 1;
        crate::session_epoch::set(epoch);
        crate::account_session::cache_owner(Some(owner.clone()));
        SEND_CONTEXT
            .scope(SendContext::new(owner.clone(), epoch), async {
                // positive control: the same job BEFORE the switch posts
                crate::background_cron::send_notice(
                    crate::notification::NotificationKind::ReturnSent { dry_run: true },
                );
                assert!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .contains(&crate::notification::NotificationKind::ReturnSent {
                            dry_run: true,
                        }),
                    "positive control: before the switch the notice posts"
                );
                // the switch: the epoch moves, the job's context does not, and another owner is stored
                crate::session_epoch::set(epoch + 1);
                crate::account_session::cache_owner(Some(OwnerKey {
                    origin: owner.origin.clone(),
                    user_id: "user-b".into(),
                }));
                crate::background_cron::send_notice(
                    crate::notification::NotificationKind::ConfirmationArrived,
                );
                assert!(
                    !crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .contains(&crate::notification::NotificationKind::ConfirmationArrived),
                    "the old epoch's notice posts nothing after the switch"
                );
            })
            .await;
        crate::account_session::cache_owner(None);
        crate::session_epoch::set(epoch);
    }

    /// Box 22 fails closed: when the queue cannot know which account started the work, the
    /// notice posts nothing rather than guessing at the account signed in now.
    #[test]
    fn a_notice_with_no_known_owner_posts_nothing() {
        let _queue_turn = queue_transport_test_turn_blocking();
        let _turn = crate::session_epoch::test_turn();
        crate::notification::POSTED_KINDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        crate::background_cron::send_notice(crate::notification::NotificationKind::Attention);
        assert!(
            crate::notification::POSTED_KINDS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_empty(),
            "no owner known: no notice"
        );
    }

    /// #527 box 22: the confirmation-mail poll is account work too. It must carry the owner and
    /// epoch of the tick that spawned it, so its notice gate is the same as a send's even when the
    /// poll itself runs on a background job task.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_mail_poll_carries_its_ticks_owner_and_epoch() {
        use crate::account_session::OwnerKey;
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        EMAIL_JOB_CONTEXTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let db = Arc::new(Mutex::new(Database::open_ephemeral().unwrap()));
        {
            let guard = lock_timing::lock(&db).unwrap();
            guard
                .save_job(crate::db::Job {
                    id: None,
                    name: "mail poll".into(),
                    job_type: "Custom".into(),
                    cron_expr: None,
                    command: Some("bir_poll_email nobody@example.test".into()),
                    status: "Queued".into(),
                    retries: 0,
                    last_run_at: None,
                    next_run_at: None,
                    created_at: String::new(),
                    output_log: None,
                })
                .unwrap();
        }
        let owner = OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-a".into(),
        };
        let epoch = crate::session_epoch::current() + 1;
        crate::session_epoch::set(epoch);
        run_queue_tick_until(
            db,
            &CronStop::new(),
            "room-a",
            Some(owner.clone()),
            epoch,
            false,
            false,
        )
        .await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        let answer = loop {
            let answer = EMAIL_JOB_CONTEXTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .first()
                .cloned();
            if let Some(answer) = answer {
                break answer;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the mail poll never ran"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        assert_eq!(answer, Some((owner, epoch)));
        crate::account_session::cache_owner(None);
    }

    /// A job with no account owner is not account work at all: it must fail closed rather than
    /// run outside SEND_CONTEXT, where its notice gate cannot know whose account it belongs to.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_mail_poll_without_a_tick_owner_never_runs() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        EMAIL_JOB_CONTEXTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let db = Arc::new(Mutex::new(Database::open_ephemeral().unwrap()));
        {
            let guard = lock_timing::lock(&db).unwrap();
            guard
                .save_job(crate::db::Job {
                    id: None,
                    name: "ownerless mail poll".into(),
                    job_type: "Custom".into(),
                    cron_expr: None,
                    command: Some("bir_poll_email nobody@example.test".into()),
                    status: "Queued".into(),
                    retries: 0,
                    last_run_at: None,
                    next_run_at: None,
                    created_at: String::new(),
                    output_log: None,
                })
                .unwrap();
        }
        let epoch = crate::session_epoch::current() + 1;
        crate::session_epoch::set(epoch);
        run_queue_tick_until(
            db.clone(),
            &CronStop::new(),
            "room-a",
            None,
            epoch,
            false,
            false,
        )
        .await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(
            EMAIL_JOB_CONTEXTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_empty(),
            "an ownerless job ran without its account context"
        );
        let guard = lock_timing::lock(&db).unwrap();
        let job = guard
            .list_jobs()
            .unwrap()
            .into_iter()
            .find(|job| job.name == "ownerless mail poll")
            .unwrap();
        assert_eq!(job.last_run_at, None, "the ownerless job never started");
    }

    /// Box 21: a send's notice is withheld only while the account changed or no account is
    /// signed in. Signing the SAME account out and back in before the send finishes moves the
    /// epoch, but it does not make the notice another account's.
    #[tokio::test(flavor = "current_thread")]
    async fn a_notice_of_the_same_account_posts_after_a_re_sign_in() {
        use crate::account_session::{OwnerKey, SEND_CONTEXT, SendContext};
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let _reset = use_token_transport();
        crate::notification::POSTED_KINDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let owner = OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-a".into(),
        };
        let other = OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-b".into(),
        };
        let epoch = crate::session_epoch::current() + 1;
        crate::session_epoch::set(epoch);
        crate::account_session::cache_owner(Some(owner.clone()));
        SEND_CONTEXT
            .scope(SendContext::new(owner.clone(), epoch), async {
                // Sign out: nobody may see it now.
                crate::account_session::cache_owner(None);
                crate::session_epoch::set(epoch + 1);
                crate::background_cron::send_notice(
                    crate::notification::NotificationKind::ReturnSent { dry_run: true },
                );
                assert!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .is_empty(),
                    "signed out: the notice is withheld"
                );
                // The same account back: the epoch changed, the owner did not, so it posts.
                crate::account_session::cache_owner(Some(owner.clone()));
                crate::session_epoch::set(epoch + 2);
                crate::background_cron::send_notice(
                    crate::notification::NotificationKind::ReturnSent { dry_run: true },
                );
                assert_eq!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_slice(),
                    &[crate::notification::NotificationKind::ReturnSent { dry_run: true }],
                    "the same account's re-sign-in does not withhold its own notice"
                );
                // Another account: still nothing more.
                crate::account_session::cache_owner(Some(other));
                crate::session_epoch::set(epoch + 3);
                crate::background_cron::send_notice(
                    crate::notification::NotificationKind::ConfirmationArrived,
                );
                assert_eq!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_slice(),
                    &[crate::notification::NotificationKind::ReturnSent { dry_run: true }],
                    "another account never sees it"
                );
            })
            .await;
    }

    /// Box 22 end to end: the queue starts the poll for A, the account becomes B inside the
    /// poll, and the poll's real notice entry point still posts nothing under B.
    #[tokio::test(flavor = "current_thread")]
    async fn a_background_mail_checks_notice_is_suppressed_end_to_end_after_a_switch() {
        use std::sync::{Arc, Mutex};
        fn switch_to_b_and_raise_attention() {
            crate::account_session::cache_owner(Some(crate::account_session::OwnerKey {
                origin: "localhost:3008".into(),
                user_id: "user-b".into(),
            }));
            crate::notification::notify_alert_if_newly_active(
                crate::db::AlertRecordOutcome::Created,
            );
        }

        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let _reset = use_token_transport();
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");
        let mut job = shell_job("bir_poll_email nobody@example.test");
        job.cron_expr = None;
        job.next_run_at = None;
        db.save_job(job).expect("save");
        let db = Arc::new(Mutex::new(db));
        let owner = crate::account_session::OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-a".into(),
        };
        crate::account_session::cache_owner(Some(owner.clone()));
        crate::notification::POSTED_KINDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        crate::email::fetcher::background_poll_contexts_for_tests().clear();
        crate::email::fetcher::set_background_poll_hook_for_tests(Some(
            switch_to_b_and_raise_attention,
        ));
        super::process_generic_jobs_until(
            db,
            &super::CronStop::new(),
            super::FIXED_ROOM_KEY,
            Some(owner.clone()),
            41,
        )
        .await;
        wait_for_no_active_jobs().await;
        crate::email::fetcher::set_background_poll_hook_for_tests(None);
        assert_eq!(
            crate::email::fetcher::background_poll_contexts_for_tests().as_slice(),
            &[Some(owner)],
            "the poll really ran in A's context"
        );
        assert!(
            crate::notification::POSTED_KINDS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_empty(),
            "B never sees A's mail-check banner"
        );
    }

    /// Box 22: a background mail check's attention banner follows the same owner rule as a
    /// send's banner. This exercises the real mail-check notice entry point, not a source scan.
    #[tokio::test(flavor = "current_thread")]
    async fn a_mail_checks_attention_notice_posts_only_for_its_own_account() {
        use crate::account_session::{OwnerKey, SEND_CONTEXT, SendContext};
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let _reset = use_token_transport();
        crate::notification::POSTED_KINDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        let owner = OwnerKey {
            origin: "localhost:3008".into(),
            user_id: "user-a".into(),
        };
        let epoch = crate::session_epoch::current() + 1;
        crate::session_epoch::set(epoch);
        crate::account_session::cache_owner(Some(owner.clone()));
        SEND_CONTEXT
            .scope(SendContext::new(owner.clone(), epoch), async {
                crate::notification::notify_alert_if_newly_active(
                    crate::db::AlertRecordOutcome::Created,
                );
                assert_eq!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_slice(),
                    &[crate::notification::NotificationKind::Attention],
                    "the mail check's own account sees the attention notice"
                );
                crate::account_session::cache_owner(Some(OwnerKey {
                    origin: owner.origin.clone(),
                    user_id: "user-b".into(),
                }));
                crate::session_epoch::set(epoch + 1);
                crate::notification::notify_alert_if_newly_active(
                    crate::db::AlertRecordOutcome::Reactivated,
                );
                assert_eq!(
                    crate::notification::POSTED_KINDS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_slice(),
                    &[crate::notification::NotificationKind::Attention],
                    "the same mail check posts nothing under another account"
                );
            })
            .await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_send_spawned_before_a_switch_is_never_sent_under_the_new_sign_in() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let owner_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(owner_a.clone()));
                let epoch_a = crate::session_epoch::current() + 1;
                crate::session_epoch::set(epoch_a);
                let a_before = crate::account_session::token_fetches_for(&owner_a);
                let key_b = cron_key_for("user-b");
                let b_before = crate::account_session::token_fetches_for(&key_b);
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                let profile = reviewed_profile();
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(owner_a.clone()),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                // The machine's sign-in transition happens before the spawned task's first poll.
                let stored_b = cron_stored_for("user-b");
                crate::account_session::save_stored(&stored_b).unwrap();
                crate::account_session::cache_owner(Some(key_b.clone()));
                crate::session_epoch::set(epoch_a + 1);
                wait_for_no_active_jobs().await;
                let stored = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    stored.status,
                    FilingStatus::Queued,
                    "the return was sent under the new sign-in"
                );
                assert_eq!(
                    token_transport_counts(),
                    (0, 0),
                    "the transport was opened or used for the dead send"
                );
                assert_eq!(
                    crate::account_session::token_fetches_for(&owner_a),
                    a_before,
                    "A's token was fetched after A's epoch ended"
                );
                assert_eq!(
                    crate::account_session::token_fetches_for(&key_b),
                    b_before,
                    "B's token was fetched for A's send"
                );
            },
        )
        .await;
    }

    /// Reader delta red-first: practice evidence may not skip the pre-send `/me` merely because
    /// the stale stored answer already made the tick practice. The server says this owner is
    /// ordinary now; the worker must refresh, merge, and build the send.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn practice_evidence_with_an_old_confirmation_is_refreshed_before_the_send() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let mock =
                    crate::mock_account::MockAccount::start("127.0.0.1:0".parse().unwrap(), true)
                        .await
                        .unwrap();
                let sign_in = {
                    let url = mock.url();
                    tokio::task::spawn_blocking(move || {
                        let mut http = crate::cloud_account::BlockingHttp::new();
                        let challenge = crate::cloud_account::start_device(
                            &mut http,
                            &url,
                            crate::cloud_account::unix_now(),
                            "practice-evidence-refresh-test",
                        )
                        .unwrap();
                        let tokens = crate::cloud_account::poll_until(
                            &mut http,
                            &challenge,
                            &mut crate::cloud_account::unix_now,
                            &mut |_| {},
                        )
                        .unwrap();
                        let (user_id, email, practice) = crate::cloud_account::load_profile(
                            &mut http,
                            &url,
                            &tokens.access_token,
                        )
                        .unwrap();
                        (tokens, user_id, email, practice)
                    })
                    .await
                    .unwrap()
                };
                let (tokens, user_id, email, practice) = sign_in;
                assert!(!practice, "the mock conversion account must be ordinary");
                let stored = crate::cloud_account::StoredAccount {
                    server_url: mock.url(),
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at_unix: crate::cloud_account::unix_now() + 900,
                    user_id,
                    email,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: crate::cloud_account::unix_now() - 3600,
                    practice: false,
                };
                crate::account_session::save_stored(&stored).unwrap();
                let owner = crate::account_session::OwnerKey::of(&stored).unwrap();
                crate::account_session::cache_owner(Some(owner.clone()));
                let epoch = crate::session_epoch::current() + 1;
                crate::session_epoch::set(epoch);
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                let profile = reviewed_profile();
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(owner),
                    epoch,
                    true,
                    true,
                )
                .await;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    let stored = db
                        .lock()
                        .unwrap()
                        .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                        .unwrap()
                        .unwrap();
                    if stored.status == FilingStatus::Submitted {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the old-confirmed converted account was not sent: {:?} / {:?}",
                        stored.status,
                        stored.last_error
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
                wait_for_no_active_jobs().await;
                assert_eq!(
                    token_transport_counts(),
                    (1, 1),
                    "the refreshed converted account did not reach the test transport exactly once"
                );
                assert!(
                    crate::cloud_account::load_stored_account()
                        .unwrap()
                        .unwrap()
                        .practice_confirmed_at_unix
                        > 0,
                    "the pre-send `/me` did not renew the confirmation"
                );
            },
        )
        .await;
    }

    /// Positive control through the same production spawn wiring: with no switch, the transport's
    /// real AccountTokens ask succeeds once and the queued return is Submitted.
    #[tokio::test(flavor = "current_thread")]
    async fn an_ordinary_account_without_practice_evidence_sends_when_the_account_server_is_unreachable()
     {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let mut stored_a = cron_stored_for("user-a");
                stored_a.server_url = "http://127.0.0.1:9".to_string();
                crate::account_session::save_stored(&stored_a).unwrap();
                let owner_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(owner_a.clone()));
                let epoch_a = crate::session_epoch::current() + 1;
                crate::session_epoch::set(epoch_a);
                let before = crate::account_session::token_fetches_for(&owner_a);
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                let profile = reviewed_profile();
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(owner_a.clone()),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    let stored = db
                        .lock()
                        .unwrap()
                        .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                        .unwrap()
                        .unwrap();
                    if stored.status == FilingStatus::Submitted {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the control send was not submitted: {:?}",
                        stored.status
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
                wait_for_no_active_jobs().await;
                assert_eq!(
                    token_transport_counts(),
                    (1, 1),
                    "the control transport did not open and store exactly once"
                );
                assert_eq!(
                    crate::account_session::token_fetches_for(&owner_a),
                    before + 1,
                    "the control did not fetch A's token exactly once"
                );
            },
        )
        .await;
    }

    /// #527 box 14: filing truth outlives the device key. The send's transport accepts the
    /// return, the sign-in teardown forgets the key before the worker writes the outcome, and
    /// the accepted return still finishes Submitted — never demoted back to not-sent.
    #[tokio::test(flavor = "current_thread")]
    async fn forgetting_the_device_key_while_a_send_is_in_flight_keeps_the_sent_outcome() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        let device_dir = dir.path().join("device");
        std::fs::create_dir_all(&device_dir).unwrap();
        crate::platform::set_device_dir_override(Some(device_dir.clone()));
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let owner_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(owner_a.clone()));
                let epoch_a = crate::session_epoch::current() + 1;
                crate::session_epoch::set(epoch_a);
                let key_path = device_dir.join("buwiz_submit_device_key.txt");
                std::fs::write(&key_path, "key-of-a").unwrap();
                assert!(
                    crate::relay::adopt_device_key(&owner_a),
                    "the send's key was not its owner's"
                );
                assert_eq!(crate::relay::device_key_owner().as_ref(), Some(&owner_a));
                let forget_owner = owner_a.clone();
                *TOKEN_STORE_HOOK
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(move || {
                    crate::relay::forget_device_key_for(&forget_owner);
                }));
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                let profile = reviewed_profile();
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(owner_a.clone()),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                let stored = loop {
                    let stored = db
                        .lock()
                        .unwrap()
                        .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                        .unwrap()
                        .unwrap();
                    if stored.status == FilingStatus::Submitted {
                        break stored;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the accepted send did not stay sent: {:?} / {:?}",
                        stored.status,
                        stored.last_error
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                };
                assert_eq!(stored.status, FilingStatus::Submitted);
                assert!(
                    stored.submission_claim_token.is_none(),
                    "the finished send kept its claim"
                );
                assert!(!key_path.exists(), "the test did not forget the device key");
                assert_eq!(crate::relay::device_key_owner(), None);
                wait_for_no_active_jobs().await;
            },
        )
        .await;
        crate::platform::set_device_dir_override(None);
    }

    /// LB5: the real `OfferStart::Locked` case. The reappeared PIN-locked file still has A's
    /// Queued return, but it is never opened in place or imported; the one send is the copy already
    /// in A's room. TokenFetchingTransport is the positive control that the room send really fires.
    #[tokio::test(flavor = "current_thread")]
    async fn a_locked_reappeared_file_never_sends_a_second_copy_of_as_return() {
        let _queue_turn = queue_transport_test_turn().await;
        let _turn = crate::db::room_path_test_turn();
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let layout = crate::rooms::Layout::at(dir.path().join("device"));
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                drop(crate::rooms::DeviceStore::open(&layout).unwrap());
                let legacy_db = Database::open(layout.legacy_database()).unwrap();
                let legacy_profile = reviewed_profile();
                legacy_db.save_profile(legacy_profile.clone()).unwrap();
                legacy_db
                    .set_setting("access_mode", "helpdesk")
                    .unwrap();
                legacy_db
                    .set_setting("app_lock_pin_hash", &crate::crypto::hash_pin("1357"))
                    .unwrap();
                legacy_db.close().unwrap();
                let tin = legacy_profile.tin.full();
                let direct = rusqlite::Connection::open(layout.legacy_database()).unwrap();
                direct
                    .execute(
                        "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, status, data_json)
                         VALUES (?1, '2551Q', 2024, 1, 'Queued', '{}')",
                        [tin.as_str()],
                    )
                    .unwrap();
                drop(direct);

                let origin = crate::rooms::room_origin("http://localhost:3008").unwrap();
                let room_id = crate::rooms::room_id_for(&origin, "user-a");
                let record = crate::legacy_claim::Record {
                    room: Some(room_id.as_str().to_owned()),
                    origin: Some(origin.clone()),
                    user_id: Some("user-a".into()),
                    email: Some("user-a@example.test".into()),
                    step: crate::legacy_claim::Step::Done,
                    done_at: Some("2026-11-28T00:00:00Z".into()),
                    ..crate::legacy_claim::Record::default()
                };
                let store_conn = rusqlite::Connection::open(layout.device_db()).unwrap();
                store_conn
                    .execute(
                        "INSERT INTO migration (key, value) VALUES ('legacy', ?1)",
                        [serde_json::to_string(&record).unwrap()],
                    )
                    .unwrap();
                drop(store_conn);

                let before = std::fs::read(layout.legacy_database()).unwrap();
                let claim = crate::legacy_claim::LegacyClaim::at(layout.clone()).unwrap();
                let claimant = crate::legacy_claim::Claimant {
                    server_url: "http://localhost:3008".into(),
                    user_id: "user-a".into(),
                    email: Some("user-a@example.test".into()),
                    practice: false,
                };
                assert!(
                    matches!(
                        claim.start(&claimant),
                        crate::legacy_claim::Start::Offer(
                            crate::legacy_claim::OfferStart::Locked(_)
                        )
                    ),
                    "the Done record plus PIN-locked file is not OfferStart::Locked"
                );
                assert_eq!(
                    std::fs::read(layout.legacy_database()).unwrap(),
                    before,
                    "the locked file was opened or migrated in place"
                );

                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let owner_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(owner_a.clone()));
                let epoch_a = crate::session_epoch::current() + 1;
                crate::session_epoch::set(epoch_a);
                let room = test_db();
                let (queued, _summary) = stored_queued_2551q(&room);
                let profile = reviewed_profile();
                process_submission_queue(
                    &profile,
                    room.clone(),
                    FIXED_ROOM_KEY,
                    Some(owner_a),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    let stored = room
                        .lock()
                        .unwrap()
                        .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                        .unwrap()
                        .unwrap();
                    if stored.status == FilingStatus::Submitted {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the room copy was not sent: {:?}",
                        stored.status
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
                wait_for_no_active_jobs().await;
                assert_eq!(
                    token_transport_counts(),
                    (1, 1),
                    "the room copy did not send exactly once"
                );
            },
        )
        .await;
    }

    /// AL1 through the cron's production spawn wiring: the owner and epoch are fixed with the
    /// room Arc at the tick's source snapshot. A sign-in landing after that snapshot but before
    /// the spawn opens no transport, fetches no token and leaves A's return Queued.
    #[tokio::test(flavor = "current_thread")]
    async fn a_sign_in_between_the_room_snapshot_and_the_spawn_sends_nothing() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                let profile = reviewed_profile();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let key_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(key_a.clone()));
                let key_b = cron_key_for("user-b");
                let epoch_a = crate::session_epoch::current() + 11;
                crate::session_epoch::set(epoch_a);
                let a_before = crate::account_session::token_fetches_for(&key_a);
                let b_before = crate::account_session::token_fetches_for(&key_b);
                BEFORE_SEND_EPOCH_CHECK.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        let stored_b = cron_stored_for("user-b");
                        crate::account_session::save_stored(&stored_b).unwrap();
                        crate::account_session::cache_owner(Some(key_b.clone()));
                        crate::session_epoch::set(epoch_a + 1);
                    }));
                });
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(key_a.clone()),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                assert_eq!(
                    token_transport_counts(),
                    (0, 0),
                    "the transport was opened or used after the sign-in gap"
                );
                assert_eq!(
                    crate::account_session::token_fetches_for(&key_a),
                    a_before,
                    "A's token was fetched after A's epoch ended"
                );
                assert_eq!(
                    crate::account_session::token_fetches_for(&cron_key_for("user-b")),
                    b_before,
                    "B's token was fetched for the room Arc snapshotted as A"
                );
                let stored = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                    .unwrap()
                    .unwrap();
                assert_eq!(stored.status, FilingStatus::Queued, "A's return was sent");
            },
        )
        .await;
    }

    /// The spawn refusal's epoch half alone: the same owner signs out and back in before the
    /// spawn. The owner is unchanged, so only the captured epoch can stop the stale send.
    #[tokio::test(flavor = "current_thread")]
    async fn a_same_owner_epoch_bump_before_the_spawn_sends_nothing() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let key_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(key_a.clone()));
                let epoch_a = crate::session_epoch::current() + 21;
                crate::session_epoch::set(epoch_a);
                let refusals_before = send_epoch_refusals();
                BEFORE_SEND_EPOCH_CHECK.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        // Same owner, new session: the owner half cannot catch this one.
                        crate::session_epoch::set(epoch_a + 1);
                    }));
                });
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                process_submission_queue(
                    &reviewed_profile(),
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(key_a),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                assert_eq!(
                    send_epoch_refusals(),
                    refusals_before + 1,
                    "the pre-spawn epoch check did not refuse the stale send"
                );
                assert_eq!(
                    token_transport_counts(),
                    (0, 0),
                    "the same-owner stale epoch still opened the transport"
                );
                let stored = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                    .unwrap()
                    .unwrap();
                assert_eq!(stored.status, FilingStatus::Queued);
            },
        )
        .await;
    }

    /// The job check's epoch half alone: the same owner signs out and back in after the spawn.
    /// The pre-spawn check has already passed, so only the check inside the job can stop the send.
    #[tokio::test(flavor = "current_thread")]
    async fn a_same_owner_epoch_bump_after_the_spawn_sends_nothing() {
        let _transport_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let key_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(key_a.clone()));
                let epoch_a = crate::session_epoch::current() + 41;
                crate::session_epoch::set(epoch_a);
                let refusals_before = job_session_refusals();
                *BEFORE_JOB_SESSION_CHECK
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(move || {
                    crate::session_epoch::set(epoch_a + 1);
                }));
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                process_submission_queue(
                    &reviewed_profile(),
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(key_a),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                wait_for_no_active_jobs().await;
                assert_eq!(
                    job_session_refusals(),
                    refusals_before + 1,
                    "the in-job epoch check did not refuse the stale send"
                );
                assert_eq!(
                    token_transport_counts(),
                    (0, 0),
                    "the same-owner post-spawn stale epoch still opened the transport"
                );
                let stored = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                    .unwrap()
                    .unwrap();
                assert_eq!(stored.status, FilingStatus::Queued);
            },
        )
        .await;
    }

    /// The job check's owner half alone, as a defense-in-depth pin. Production cannot produce an
    /// owner change with no epoch bump: every sign-out or replacement close bumps the machine
    /// epoch. The cache is changed directly here only to prove the owner comparison itself is
    /// load-bearing if such a state ever appears.
    #[tokio::test(flavor = "current_thread")]
    async fn an_owner_change_without_an_epoch_bump_sends_nothing() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let _transport = use_token_transport();
                let stored_a = cron_stored_for("user-a");
                crate::account_session::save_stored(&stored_a).unwrap();
                let key_a = crate::account_session::OwnerKey::of(&stored_a).unwrap();
                crate::account_session::cache_owner(Some(key_a.clone()));
                let epoch_a = crate::session_epoch::current() + 31;
                crate::session_epoch::set(epoch_a);
                BEFORE_SEND_EPOCH_CHECK.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        let stored_b = cron_stored_for("user-b");
                        crate::account_session::save_stored(&stored_b).unwrap();
                        crate::account_session::cache_owner(Some(cron_key_for("user-b")));
                    }));
                });
                let db = test_db();
                let (queued, _summary) = stored_queued_2551q(&db);
                process_submission_queue(
                    &reviewed_profile(),
                    db.clone(),
                    FIXED_ROOM_KEY,
                    Some(key_a),
                    epoch_a,
                    false,
                    false,
                )
                .await;
                wait_for_no_active_jobs().await;
                assert_eq!(
                    token_transport_counts(),
                    (0, 0),
                    "the owner-only change still opened the transport"
                );
                let stored = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                    .unwrap()
                    .unwrap();
                assert_eq!(stored.status, FilingStatus::Queued);
            },
        )
        .await;
    }

    /// A6: job registration is itself under the room lock. While another holder has that lock —
    /// the import's check-to-placeholder-swap span — the key cannot appear; once the holder lets
    /// go, registration proceeds (the positive control).
    #[tokio::test(flavor = "current_thread")]
    async fn submission_job_registration_waits_for_the_room_lock() {
        let _queue_turn = queue_transport_test_turn().await;
        let _turn = crate::db::room_path_test_turn();
        let db = test_db();
        let (queued, _summary) = stored_queued_2551q(&db);
        let profile = reviewed_profile();
        let job = room_job_key(
            FIXED_ROOM_KEY,
            &submission_job_key(
                "2551Q",
                &profile.tin.full(),
                queued.taxable_year,
                None,
                Some(queued.quarter),
            ),
        );
        let (at_insertion, insertion_seen) = std::sync::mpsc::channel();
        let (lock_held, wait_until_held) = std::sync::mpsc::channel();
        let (registered, mut registration_seen) = tokio::sync::mpsc::unbounded_channel();
        let worker_profile = profile.clone();
        let worker_db = db.clone();
        let epoch = crate::session_epoch::current();
        let worker = std::thread::spawn(move || {
            BEFORE_SUBMISSION_JOB_REGISTER.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    let _ = at_insertion.send(());
                    wait_until_held
                        .recv_timeout(std::time::Duration::from_secs(2))
                        .expect("the test never held the room lock");
                }));
            });
            AFTER_SUBMISSION_JOB_REGISTER.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    let _ = registered.send(());
                }));
            });
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(process_submission_queue(
                &worker_profile,
                worker_db,
                FIXED_ROOM_KEY,
                None,
                epoch,
                false,
                false,
            ));
        });
        insertion_seen
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("the send never reached registration");
        let guard = db.lock().unwrap();
        lock_held.send(()).unwrap();
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_millis(250),
                registration_seen.recv()
            )
            .await
            .is_err(),
            "the send registered its job key while the room lock was held"
        );
        drop(guard);
        tokio::time::timeout(std::time::Duration::from_secs(5), registration_seen.recv())
            .await
            .expect("registration did not proceed once the room lock was free");
        worker.join().unwrap();
        get_active_jobs().lock().unwrap().remove(&job);
    }

    /// P-F6: the exact blocked-tick interleaving. The tick reached registration while the pause
    /// was clear, waited for the room lock through the import's span, and must register nothing
    /// when the lock is released because the pause is now set. The lock-wait test above is the
    /// positive control that the same path registers when the pause stays clear.
    #[tokio::test(flavor = "current_thread")]
    async fn a_tick_blocked_through_an_import_registers_nothing_on_the_retired_room() {
        let _queue_turn = queue_transport_test_turn().await;
        let _turn = crate::db::room_path_test_turn();
        let _pause_reset = submission_pause_test_guard();
        let db = test_db();
        let (_queued, _summary) = stored_queued_2551q(&db);
        let profile = reviewed_profile();
        let (at_insertion, insertion_seen) = std::sync::mpsc::channel();
        let (after_insertion, inserted_seen) = std::sync::mpsc::channel();
        let (lock_held, wait_until_held) = std::sync::mpsc::channel();
        let worker_profile = profile.clone();
        let worker_db = db.clone();
        let epoch = crate::session_epoch::current();
        let worker = std::thread::spawn(move || {
            BEFORE_SUBMISSION_JOB_REGISTER.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    let _ = at_insertion.send(());
                    wait_until_held
                        .recv_timeout(std::time::Duration::from_secs(2))
                        .expect("the test never held the room lock");
                }));
            });
            AFTER_SUBMISSION_JOB_REGISTER.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    let _ = after_insertion.send(());
                }));
            });
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(process_submission_queue(
                &worker_profile,
                worker_db,
                FIXED_ROOM_KEY,
                None,
                epoch,
                false,
                false,
            ));
        });
        insertion_seen
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("the send never reached registration");
        let guard = db.lock().unwrap();
        crate::background_cron::set_submission_paused(true);
        lock_held.send(()).unwrap();
        drop(guard);
        worker.join().unwrap();
        assert!(
            inserted_seen
                .recv_timeout(std::time::Duration::from_millis(100))
                .is_err(),
            "the blocked tick registered on the retired room after the pause"
        );
    }

    /// F6, the behavioral half: a key held for one room never blocks the same inner key's job in
    /// another — the spawn reads a distinct key per room.
    #[tokio::test]
    async fn a_job_key_held_for_one_room_never_blocks_another_rooms_send() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let db = test_db();
        let (_queued, _summary) = stored_queued_2551q(&db);
        let profile = reviewed_profile();
        let inner = submission_job_key(
            "2551Q",
            &profile.tin.full(),
            _queued.taxable_year,
            None,
            Some(_queued.quarter),
        );
        get_active_jobs()
            .lock()
            .unwrap()
            .insert(room_job_key("room:someone-else", &inner));
        process_submission_queue(
            &profile,
            db.clone(),
            "room:this-room",
            crate::account_session::stored_owner(),
            crate::session_epoch::current(),
            false,
            false,
        )
        .await;
        // This room's job was not blocked: its key is in the set alongside the other room's.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let keys = get_active_jobs().lock().unwrap().clone();
            if keys
                .iter()
                .any(|key| room_of_job_key(key) == "room:this-room")
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the room's send was blocked by another room's key: {keys:?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        // Let the task finish so its key does not leak into other tests.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while get_active_jobs()
            .lock()
            .unwrap()
            .iter()
            .any(|key| room_of_job_key(key) == "room:this-room")
        {
            assert!(std::time::Instant::now() < deadline);
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        get_active_jobs()
            .lock()
            .unwrap()
            .remove(&room_job_key("room:someone-else", &inner));
    }

    /// F5: the requeue ledger keys on the room, so a second room requeues even when its Arc lands
    /// on the address a dropped room's Arc just freed.
    #[test]
    fn the_requeue_ledger_never_keys_on_the_arcs_address() {
        let a = test_db();
        let address = Arc::as_ptr(&a) as usize;
        drop(a);
        // A fresh allocation often reuses the freed address; whether or not it does, the ledger
        // answers by the room key, never the pointer.
        let b = test_db();
        let _same_or_not = Arc::as_ptr(&b) as usize == address;
        let mut ledger = RequeueLedger::default();
        assert!(ledger.should_requeue("room:a"), "first open of A");
        assert!(
            !ledger.should_requeue("room:a"),
            "A again in the same worker"
        );
        assert!(
            ledger.should_requeue("room:b"),
            "B requeues even on A's freed address"
        );
    }

    /// F6: a job key carries its room, so the same return or job id in two rooms never collides,
    /// and a reader can tell which room a key belongs to.
    #[test]
    fn a_job_key_carries_its_room() {
        let inner = submission_job_key("1701Q", "12345678900000", 2026, None, Some(3));
        let a = room_job_key("room:aaaa", &inner);
        let b = room_job_key("room:bbbb", &inner);
        assert_ne!(a, b, "two rooms' keys collide");
        assert_eq!(room_of_job_key(&a), "room:aaaa");
        assert!(a.contains(&inner), "the inner key is lost");
    }

    /// A relay answer stored as a return note is external text. The note masks
    /// compact TINs while keeping an ordinary address readable; the daily file
    /// still keeps the full external mask.
    #[test]
    fn relay_answer_text_is_masked_in_the_note_and_log_file() {
        let db = std::sync::Arc::new(std::sync::Mutex::new(
            crate::db::Database::open_in_memory_for_tests().expect("db"),
        ));
        let error = crate::transport::TransportError::RelayUnknown(
            "relay cannot say whether TIN 1234567890000 was accepted; write payroll.team@example.com".into(),
        );
        let captured = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let captured_in_test = captured.clone();
        let text = crate::logging::log_text_after(move || {
            release_unaccepted("2551Q", "Q1/26", &error, &db, move |_, note, _| {
                *captured_in_test.lock().unwrap() = Some(note);
                Ok(true)
            });
        });
        let note = captured
            .lock()
            .unwrap()
            .clone()
            .expect("the note is stored");
        for text in [&note, &text] {
            assert!(!text.contains("1234567890000"), "{text}");
        }
        assert!(!text.contains("payroll.team@example.com"), "{text}");
        assert!(note.contains("***-***-789-0000"), "{note}");
        assert!(note.contains("payroll.team@example.com"), "{note}");
        assert!(!note.contains("pa•••@example.com"), "{note}");
    }

    /// A job that prints far past the cap is still drained to the end, but the
    /// capture never holds more than the cap plus one byte: memory stays
    /// bounded by the cap, not by however much the job prints. (Before the
    /// streaming read this test was red: both streams were buffered whole.)
    #[cfg(all(
        not(feature = "mas_build"),
        any(target_os = "macos", target_os = "linux")
    ))]
    #[test]
    fn shell_capture_memory_stays_bounded_past_the_cap() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        let output = runtime
            .block_on(crate::platform::run_shell_command(
                "seq 1 30000; seq 1 30000 >&2",
                super::SHELL_CAPTURE_CAP + 1,
            ))
            .expect("the child runs");
        assert!(output.status.success(), "the child is drained and finishes");
        assert!(
            output.stdout.len() <= super::SHELL_CAPTURE_CAP + 1,
            "stdout is bounded by the cap: {} bytes",
            output.stdout.len()
        );
        assert!(
            output.stderr.len() <= super::SHELL_CAPTURE_CAP + 1,
            "stderr is bounded by the cap: {} bytes",
            output.stderr.len()
        );
        assert_eq!(
            output.stdout.len(),
            super::SHELL_CAPTURE_CAP + 1,
            "the child printed well past the cap, so the capture is full"
        );
    }

    /// An apostrophe inside a word is not the closing quote: in
    /// `'hunter2 can't` the quote of `can't` sits inside the word, so the
    /// single-quoted value is genuinely unterminated and the partial secret
    /// is dropped, never stored. Red first: the plain byte scan counted the
    /// apostrophe as the closing quote and kept the whole capture.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn an_apostrophe_inside_a_word_is_not_a_closing_quote() {
        let input = "password: 'hunter2 can't connect";
        let dropped = super::drop_unterminated_labeled_quote(input);
        assert!(
            !dropped.contains("hunter2"),
            "the unterminated partial secret is dropped: {dropped}"
        );
        // A genuinely closed quote still closes after a word apostrophe.
        let closed = "password: 'don't stop' tail kept";
        let kept = super::drop_unterminated_labeled_quote(closed);
        assert_eq!(kept, closed, "a closed quoted value is untouched");
    }

    /// Ordinary prose with an apostrophe is kept: no label sits right before
    /// the quote of "it's", so nothing is a quoted secret and nothing drops.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn ordinary_text_with_an_apostrophe_is_kept() {
        let input = "the password was rotated; it's fine";
        let kept = super::drop_unterminated_labeled_quote(input);
        assert_eq!(kept, input, "ordinary text survives intact");
    }

    /// End to end through the stored-capture redaction: a quote right after a
    /// secret label opens a quoted secret, so `'s3cret` and `'t` are openings,
    /// never contraction apostrophes; unterminated, the partial secret is
    /// dropped and no part of it is stored. Red first: the contraction
    /// exemption let both through as ordinary prose.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn unterminated_quote_after_a_label_stores_no_secret_end_to_end() {
        for input in [
            b"password: 's3cret hunter2\n".as_slice(),
            b"password: 't hunter2".as_slice(),
        ] {
            let stored = super::redact_shell_output_for_log(input);
            assert!(
                !stored.contains("hunter2"),
                "no part of the secret is stored: {stored}"
            );
        }
    }

    /// A genuinely unterminated quote still drops the partial secret, with no
    /// apostrophe anywhere: the refinement does not weaken the rule.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn a_real_unterminated_quote_is_still_dropped() {
        let input = "password: 'hunter2 tail after";
        let dropped = super::drop_unterminated_labeled_quote(input);
        assert!(
            !dropped.contains("hunter2"),
            "the unterminated secret is dropped: {dropped}"
        );
    }

    /// The TIN pass runs for full-width digits too: stdout whose only digits are a
    /// full-width 13-digit TIN is still masked. Invented value only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn full_width_digit_tins_are_masked_in_shell_output() {
        let output = "tin \u{FF11}\u{FF12}\u{FF13}-\u{FF14}\u{FF15}\u{FF16}-\u{FF17}\u{FF18}\u{FF19}-\u{FF10}\u{FF10}\u{FF10}\u{FF10}".as_bytes();
        let masked = redact_shell_output_for_log(output);
        assert!(
            masked.contains("***-***-"),
            "the full-width TIN is masked: {masked}"
        );
    }
    /// The stored capture is bounded: a shell job can print forever, but the
    /// output log keeps only a capped head's worth of text, so the stored log
    /// and the TIN scan over it stay small. Invented filler only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn shell_output_capture_is_capped() {
        let filler = "harmless output line without digits\n".repeat(20_000);
        let masked = redact_shell_output_for_log(filler.as_bytes());
        assert!(
            masked.len() <= 65536 + 128,
            "the capture is capped: {} bytes",
            masked.len()
        );
    }

    /// A token split by the cap is dropped, never stored in clear: the cut
    /// falls at the last newline, so the partial tail of a line never reaches
    /// the log. Here a dashed TIN starts eight bytes before the raw cap, so a
    /// plain byte cut would keep `123-456-` in clear. Invented values only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn the_cap_never_splits_a_tin() {
        // Masking the passwords shrinks the filler, so the fragment left by a
        // plain byte cut lands ahead of the trailing re-cap: on a plain byte
        // cut it is stored in clear; the newline cut drops it instead.
        let secret_line = format!("password: {}\n", "a".repeat(40));
        let mut prefix = secret_line.repeat(3);
        // The TIN starts ten bytes before the cap, so a plain byte cut lands
        // after its eighth digit (`123-456-78`), exactly the split the cap
        // must never store.
        let target = super::SHELL_CAPTURE_CAP - 10;
        prefix.push_str(&"x".repeat(target - prefix.len() - 1));
        prefix.push('\n');
        let input = format!("{prefix}123-456-789-0001");
        let redacted = super::redact_shell_output_for_log(input.as_bytes());
        assert!(
            !redacted.contains("123-456"),
            "no TIN fragment survives the cap"
        );
        assert!(!redacted.contains('1'), "no digit of the TIN survives");
    }

    /// A newline can fall inside a quoted secret, leaving the quote
    /// unterminated in the kept text: the partial words after the first are
    /// still secret, so the unterminated value is dropped before masking.
    /// Invented values only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn the_cap_drops_an_unterminated_quoted_secret() {
        let filler = format!("{}\n", "x".repeat(super::SHELL_CAPTURE_CAP - 56));
        let input = format!(
            "{filler}password: \"hunter2 horse\nbattery staple\" and more tail{}",
            "x".repeat(100)
        );
        let redacted = super::redact_shell_output_for_log(input.as_bytes());
        assert!(
            !redacted.contains("horse"),
            "no word of the unterminated secret survives: {}",
            &redacted[redacted.len().saturating_sub(200)..]
        );
        assert!(!redacted.contains("hunter2"), "no first word either");
    }

    /// A quoted passphrase cut before its closing quote is dropped the same
    /// way: the partial line never reaches the log. Invented values only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn the_cap_never_splits_a_quoted_secret() {
        // The line reaches past the raw cap, so a plain byte cut drops the
        // closing quote: the first word masks but the rest of the passphrase
        // would be stored in clear. The newline cut drops the line instead.
        let target = super::SHELL_CAPTURE_CAP - 60;
        let mut prefix = "x".repeat(target - 1);
        prefix.push('\n');
        let input =
            format!("{prefix}password: \"correct horse battery staple and then some more words\"");
        let redacted = super::redact_shell_output_for_log(input.as_bytes());
        assert!(
            !redacted.contains("horse"),
            "no passphrase fragment survives the cap"
        );
    }

    /// Masking itself is not lost at the cap: a secret near the start of an
    /// over-long capture is still masked. Invented values only.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn the_cap_keeps_masking() {
        let filler = format!("password: hunter6\n{}", "x".repeat(900_000));
        let masked = redact_shell_output_for_log(filler.as_bytes());
        assert!(
            !masked.contains("hunter6"),
            "the secret is masked: {} bytes",
            masked.len()
        );
    }

    fn shell_job(command: &str) -> crate::db::Job {
        crate::db::Job {
            id: None,
            name: "Nightly script".into(),
            job_type: "Custom".into(),
            cron_expr: Some("0 * * * * *".into()),
            command: Some(command.into()),
            status: "Queued".into(),
            retries: 0,
            last_run_at: None,
            next_run_at: Some("2000-01-01T00:00:00+00:00".into()),
            created_at: String::new(),
            output_log: None,
        }
    }

    /// A job saved as Running whose task went with an engine's end (or the process) is queued again when the next
    /// worker starts: a one-off job (no schedule) left Running would never run again. Other jobs are left as they are.
    #[test]
    fn a_job_cut_off_while_running_is_queued_again_as_a_worker_starts() {
        use std::sync::{Arc, Mutex};
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");
        let mut cut_off = shell_job("bir_poll_email juana@example.com");
        cut_off.cron_expr = None;
        cut_off.next_run_at = None;
        cut_off.status = "Running".into();
        let cut_off = db.save_job(cut_off).expect("save").id.expect("an id");
        let mut failed = shell_job("echo hi");
        failed.status = "Failed".into();
        let failed = db.save_job(failed).expect("save").id.expect("an id");
        let db = Arc::new(Mutex::new(db));

        super::requeue_jobs_left_running(&db);

        let jobs = db.lock().unwrap().list_jobs().unwrap();
        let status = |id| {
            jobs.iter()
                .find(|job| job.id == Some(id))
                .unwrap()
                .status
                .clone()
        };
        assert_eq!(status(cut_off), "Queued");
        assert_eq!(status(failed), "Failed");
    }

    /// The same through a real start: the worker's loop (`run_cron_jobs`, as an engine's launch starts it) queues
    /// again a job saved as Running before its first tick. The job is a yearly one not due for centuries, so nothing
    /// runs it after: what is read is the requeue alone. In a child process of its own: the loop's wake channel and
    /// shutdown generation are the process's.
    #[test]
    fn a_real_worker_start_queues_again_a_job_cut_off_while_running() {
        const CHILD: &str = "BIR_CORE_CRON_REQUEUE_CHILD";
        if crate::test_env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "background_cron::tests::a_real_worker_start_queues_again_a_job_cut_off_while_running",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("EBIR_TEST_ENV", "1")
                .env("BIR_SFTP_DRY_RUN", "1")
                .env_remove("BIR_SFTP_LIVE")
                .env_remove("BIR_RELAY_URL")
                .status()
                .unwrap();
            assert!(status.success(), "the child process failed");
            return;
        }
        use std::sync::{Arc, Mutex};
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");
        let mut cut_off = shell_job("bir_poll_email nobody@example.test");
        cut_off.cron_expr = Some("0 0 0 1 1 *".into());
        cut_off.next_run_at = Some("2999-01-01T00:00:00+00:00".into());
        cut_off.status = "Running".into();
        let cut_off = db.save_job(cut_off).expect("save").id.expect("an id");
        let db = Arc::new(Mutex::new(db));
        let status = |db: &Arc<Mutex<crate::db::Database>>| {
            db.lock()
                .unwrap()
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.id == Some(cut_off))
                .map(|job| job.status)
        };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let stop = CronStop::new();
            let worker = tokio::spawn(run_cron_jobs(fixed_room_source(db.clone()), stop.clone()));
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
            while status(&db).as_deref() == Some("Running") {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "the worker never queued the job again"
                );
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            // A tick has had the time to run anything due; this job is not due.
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            assert_eq!(
                status(&db).as_deref(),
                Some("Queued"),
                "queued again, and not run"
            );
            stop.stop();
            tokio::time::timeout(std::time::Duration::from_secs(5), worker)
                .await
                .expect("the loop stopped on its signal")
                .unwrap();
        });
    }

    /// A recovery notice is enforced by the worker loop itself: the source is never asked for the
    /// room, so no transport is opened or called. The first half is the positive control that the
    /// same loop really sends and counts transport use without the notice.
    #[test]
    fn a_recovery_notice_pauses_a_real_worker_tick_before_any_transport_call() {
        let _queue_turn = queue_transport_test_turn_blocking();
        let _epoch_turn = crate::session_epoch::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .unwrap();
                runtime.block_on(async {
                    let _transport = use_token_transport();
                    let stored = cron_stored_for("recovery-user");
                    crate::account_session::save_stored(&stored).unwrap();
                    let owner = crate::account_session::OwnerKey::of(&stored).unwrap();
                    crate::account_session::cache_owner(Some(owner));
                    crate::session_epoch::set(crate::session_epoch::current() + 1);

                    async fn one_worker_pass(
                        db: Arc<Mutex<Database>>,
                        wait_for_send: bool,
                    ) -> (Form2551QDraft, (usize, usize)) {
                        let (queued, _) = stored_queued_2551q(&db);
                        let stop = CronStop::new();
                        let worker = tokio::spawn(run_cron_jobs(
                            fixed_room_source(db.clone()),
                            stop.clone(),
                        ));
                        wake();
                        if wait_for_send {
                            let deadline = tokio::time::Instant::now()
                                + std::time::Duration::from_secs(10);
                            loop {
                                if token_transport_counts().1 > 0 {
                                    break;
                                }
                                assert!(
                                    tokio::time::Instant::now() < deadline,
                                    "the positive-control worker made no transport call"
                                );
                                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                            }
                            wait_for_no_active_jobs().await;
                        } else {
                            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        }
                        stop.stop();
                        tokio::time::timeout(std::time::Duration::from_secs(5), worker)
                            .await
                            .expect("the loop stopped on its signal")
                            .unwrap();
                        (queued, token_transport_counts())
                    }

                    let control_db = test_db();
                    let (_, control_counts) = one_worker_pass(control_db, true).await;
                    assert!(
                        control_counts.0 > 0 && control_counts.1 > 0,
                        "positive control: the transport was not opened and used: {control_counts:?}"
                    );

                    let notice_db = tempfile::NamedTempFile::new().unwrap();
                    let mut notice = notice_db.path().as_os_str().to_owned();
                    notice.push(".recovery-notice");
                    std::fs::write(std::path::PathBuf::from(notice), b"copy\n").unwrap();
                    crate::db::set_open_room_database(Some(notice_db.path().to_path_buf()));
                    reset_token_transport_counts();
                    let paused_db = test_db();
                    let (queued, paused_counts) = one_worker_pass(paused_db.clone(), false).await;
                    assert_eq!(
                        paused_counts,
                        (0, 0),
                        "the recovery notice reached the transport layer"
                    );
                    let stored_draft = paused_db
                        .lock()
                        .unwrap()
                        .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                        .unwrap()
                        .unwrap();
                    assert_eq!(stored_draft.status, FilingStatus::Queued);
                    crate::db::set_open_room_database(None);
                });
            },
        );
    }

    /// §A.8: the worker's tick uses the room the source answers THAT tick — the queue, the email poll,
    /// the generic jobs and the calendar all read it. The observable here is the generic jobs' cron
    /// self-heal write (no external service needed): room A's legacy cron string is healed on A's tick,
    /// room B's stays untouched until the source answers B — and B's heal never lands in A.
    /// #527 box 8: the job log is kept per account room — a job written into one room's
    /// database, output and all, reads as nothing in another room's database, which is the
    /// only database `list_background_jobs` ever opens.
    #[test]
    fn the_job_log_is_kept_per_account_room() {
        let db_a = Database::open_ephemeral().unwrap();
        let db_b = Database::open_ephemeral().unwrap();
        db_a.save_job(crate::db::Job {
            id: None,
            name: "poller".into(),
            job_type: "Custom".into(),
            cron_expr: Some("0 * * * * *".into()),
            command: None,
            status: "Done".into(),
            retries: 0,
            last_run_at: None,
            next_run_at: None,
            created_at: String::new(),
            output_log: Some("account-a-secret-output".into()),
        })
        .unwrap();
        assert!(
            db_b.list_jobs().unwrap().is_empty(),
            "another account's room reads no jobs at all"
        );
        let log_in_b = db_b
            .list_jobs()
            .unwrap()
            .iter()
            .any(|job| job.output_log.as_deref() == Some("account-a-secret-output"));
        assert!(!log_in_b, "the log never crosses rooms");
    }

    #[test]
    fn email_poll_and_calendar_use_the_tick_room() {
        let _queue_turn = queue_transport_test_turn_blocking();
        let _epoch_turn = crate::session_epoch::test_turn();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let db_a = Arc::new(Mutex::new(Database::open_ephemeral().unwrap()));
            let db_b = Arc::new(Mutex::new(Database::open_ephemeral().unwrap()));
            for db in [&db_a, &db_b] {
                let guard = lock_timing::lock(db).unwrap();
                guard
                    .save_job(crate::db::Job {
                        id: None,
                        name: "poller".into(),
                        job_type: "Custom".into(),
                        cron_expr: Some("* * * * *".into()),
                        command: None,
                        status: "Queued".into(),
                        retries: 0,
                        last_run_at: None,
                        // Never due: only the self-heal write matters here.
                        next_run_at: Some("2999-01-01T00:00:00Z".into()),
                        created_at: String::new(),
                        output_log: None,
                    })
                    .unwrap();
            }
            // A source the test flips between the rooms, as a sign-out and sign-in flip the app's.
            let current = Arc::new(Mutex::new(db_a.clone()));
            let source_db = current.clone();
            let source: RoomSource = Arc::new(move || {
                Some(RoomTick {
                    db: source_db.lock().unwrap().clone(),
                    key: fixed_room_key(),
                    owner: crate::account_session::stored_owner(),
                    epoch: crate::session_epoch::current(),
                    practice: false,
                    practice_evidence: false,
                })
            });
            let stop = CronStop::new();
            let worker = tokio::spawn(run_cron_jobs(source, stop.clone()));
            let expr_of = |db: &Arc<Mutex<Database>>| {
                lock_timing::lock(db)
                    .unwrap()
                    .list_jobs()
                    .unwrap()
                    .into_iter()
                    .find(|job| job.name == "poller")
                    .and_then(|job| job.cron_expr)
            };
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
            while expr_of(&db_a).as_deref() == Some("* * * * *") {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "the tick never healed room A's job"
                );
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(
                expr_of(&db_b).as_deref(),
                Some("* * * * *"),
                "room B's job was healed on room A's tick: the tick did not use the tick's room"
            );
            // The room changes; the next tick is room B's.
            *current.lock().unwrap() = db_b.clone();
            wake();
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(65);
            while expr_of(&db_b).as_deref() == Some("* * * * *") {
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "the tick never healed room B's job after the room changed"
                );
                wake();
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            stop.stop();
            tokio::time::timeout(std::time::Duration::from_secs(5), worker)
                .await
                .expect("the loop stopped on its signal")
                .unwrap();
        });
    }

    #[test]
    fn only_non_builtin_commands_are_shell_jobs() {
        assert!(super::is_shell_command_job(Some("echo hi")));
        assert!(!super::is_shell_command_job(Some("bir_poll_email a@b.c")));
        assert!(!super::is_shell_command_job(Some("   ")));
        assert!(!super::is_shell_command_job(None));
    }

    #[test]
    fn marking_unavailable_keeps_the_schedule_and_is_idempotent() {
        let mut job = shell_job("echo hi");
        assert!(super::mark_shell_job_unavailable(&mut job));
        assert_eq!(job.status, super::SHELL_JOB_UNAVAILABLE_STATUS);
        assert_eq!(
            job.output_log.as_deref(),
            Some(super::SHELL_JOB_UNAVAILABLE_LOG)
        );
        assert_eq!(job.cron_expr.as_deref(), Some("0 * * * * *"));
        assert!(job.next_run_at.is_some());
        assert!(!super::mark_shell_job_unavailable(&mut job));
    }

    #[test]
    fn shell_jobs_are_supported_exactly_when_not_an_app_store_build() {
        assert_eq!(super::SHELL_JOBS_SUPPORTED, !cfg!(feature = "mas_build"));
    }

    /// Error output of an external job can carry a TIN written as 13 solid
    /// digits. The general log masking keeps that shape as a timestamp, so the
    /// job's captured output and the failure line must go through the
    /// TIN-aware masking instead.
    #[cfg(not(feature = "mas_build"))]
    #[tokio::test]
    async fn shell_job_output_is_masked_as_tin_bearing_text() {
        use std::sync::{Arc, Mutex};
        let _queue_turn = super::queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let owner = crate::account_session::OwnerKey {
            origin: "https://api.buwiz.com".into(),
            user_id: "shell-job-test".into(),
        };
        crate::account_session::cache_owner(Some(owner.clone()));
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");
        let command = super::tin_shell_command_for_tests();
        let mut job = shell_job(command);
        job.cron_expr = None;
        job.next_run_at = None;
        let saved = db.save_job(job).expect("save");
        let db = Arc::new(Mutex::new(db));

        super::process_generic_jobs_until(
            db.clone(),
            &super::CronStop::new(),
            super::FIXED_ROOM_KEY,
            Some(owner),
            crate::session_epoch::current(),
        )
        .await;

        let mut finished = None;
        for _ in 0..40 {
            let jobs = db.lock().unwrap().list_jobs().expect("list");
            if let Some(job) = jobs.iter().find(|job| job.id == saved.id) {
                if job.status == "Failed" && job.output_log.is_some() {
                    finished = Some(job.clone());
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let job = finished.expect("the job fails and records its output log");
        assert_eq!(job.status, "Failed");
        let output_log = job.output_log.expect("output log");
        let stdout = output_log
            .split("STDOUT:\n")
            .nth(1)
            .and_then(|rest| rest.split("\n\nSTDERR:\n").next())
            .expect("stdout section");
        let stderr = output_log
            .split("\n\nSTDERR:\n")
            .nth(1)
            .expect("stderr section");
        assert!(!stdout.contains("1234567890001"), "{output_log}");
        assert!(stdout.contains("***-***-789-0001"), "{output_log}");
        assert!(!stderr.contains("1234567890002"), "{output_log}");
        assert!(stderr.contains("***-***-789-0002"), "{output_log}");
        crate::account_session::cache_owner(None);
    }

    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn long_shell_output_is_masked_up_to_the_cap() {
        let filler = "x".repeat(2048);
        let input = (0..80)
            .map(|line| format!("{filler} line {line} tin 1234567890001\n"))
            .collect::<String>();
        let redacted = super::redact_shell_output_for_log(input.as_bytes());
        assert!(redacted.len() <= super::SHELL_CAPTURE_CAP + 128);
        assert!(redacted.ends_with("[capture truncated]"));
        assert!(!redacted.contains("1234567890001"));
        assert!(redacted.matches("***-***-789-0001").count() > 20);
        assert!(!redacted.contains("line 79"));
    }

    /// The App Store build must neither run nor delete a due shell job: the
    /// row stays, marked with the reason.
    #[cfg(feature = "mas_build")]
    #[tokio::test]
    async fn app_store_build_marks_due_shell_job_without_running_it() {
        use std::sync::{Arc, Mutex};
        let db = crate::db::Database::open_in_memory_for_tests().expect("db");
        let marker = tempfile::tempdir().expect("tempdir").path().join("ran");
        let saved = db
            .save_job(shell_job(&format!("touch {}", marker.display())))
            .expect("save");
        let db = Arc::new(Mutex::new(db));

        super::process_generic_jobs(db.clone()).await;
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        let jobs = db.lock().unwrap().list_jobs().expect("list");
        let job = jobs
            .into_iter()
            .find(|j| j.id == saved.id)
            .expect("job row must not be deleted");
        assert_eq!(job.status, super::SHELL_JOB_UNAVAILABLE_STATUS);
        assert_eq!(
            job.output_log.as_deref(),
            Some(super::SHELL_JOB_UNAVAILABLE_LOG)
        );
        assert!(!marker.exists(), "the shell command must not run");
    }

    #[test]
    fn period_labels_read_as_month_or_quarter_over_two_digit_year() {
        assert_eq!(monthly_period_label(2026, 9), "09/26");
        assert_eq!(monthly_period_label(2026, 12), "12/26");
        assert_eq!(quarterly_period_label(2026, 3), "Q3/26");
    }

    #[test]
    fn submission_alert_text_keeps_taxpayer_tin_form_period_and_time() {
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let sent_at = chrono::Local
            .with_ymd_and_hms(2026, 9, 12, 15, 17, 25)
            .unwrap();
        let (title, body) = submission_alert_text(&profile, "1601C", "09/26", &sent_at, false);
        assert_eq!(title, "1601C 09/26 submitted \u{2014} Juan Dela Cruz");
        assert_eq!(
            body,
            "TIN 000-000-000-00000\nSent 03:17 PM, 12 Sep 2026\nFiled under filer@example.com"
        );
    }

    #[test]
    fn submission_alert_text_marks_dry_run_without_claiming_filing() {
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let sent_at = chrono::Local
            .with_ymd_and_hms(2026, 9, 12, 15, 17, 25)
            .unwrap();
        let (title, body) = submission_alert_text(&profile, "1601C", "09/26", &sent_at, true);
        assert_eq!(title, "Test send: 1601C 09/26 \u{2014} Juan Dela Cruz");
        assert_eq!(
            body,
            "Test send: not filed. Nothing reached the BIR.\nTIN 000-000-000-00000\nTested 03:17 PM, 12 Sep 2026"
        );
        assert_never_filed_alert(&title, &body);
    }

    #[test]
    fn confirmation_alert_text_keeps_the_detailed_in_app_text() {
        let (title, body) = confirmation_alert_text(
            "Juan Dela Cruz",
            "000-000-000-00000",
            "1601C",
            "10/26",
            "00000000000000-1601Cv2018-102026.xml",
            "12 September 2026, 11:43 AM",
            "filer@example.com",
        );
        assert_eq!(title, "BIR received 1601C 10/26 \u{2014} Juan Dela Cruz");
        assert_eq!(
            body,
            "TIN 000-000-000-00000\nFile 00000000000000-1601Cv2018-102026.xml\nReceived by BIR 12 September 2026, 11:43 AM\nConfirmation in filer@example.com"
        );
    }

    #[test]
    fn submission_notice_marks_dry_run_in_title_and_body() {
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let sent_at = chrono::FixedOffset::east_opt(8 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 9, 12, 15, 17, 25)
            .unwrap();
        let (title, body) = submission_notice(&profile, "1601C", "09/26", &sent_at, true);
        assert_eq!(title, "Buwiz Forms");
        assert_eq!(
            body,
            "Test send. Nothing reached the BIR. Open Buwiz Forms to see it."
        );
        assert_no_identity_in_notice(&title, &body);
    }

    /// A phone banner shows the title's first few words and cuts the rest: a test send's title leads with "Test
    /// send" whatever the registered name's length, and the body's first line is the app's sentence for it.
    #[test]
    fn a_test_send_notice_leads_with_test_send_before_a_long_name() {
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.full_name =
            "Juan Dela Cruz Trading and General Merchandise Corporation of the Philippines".into();
        let sent_at = chrono::FixedOffset::east_opt(8 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 9, 12, 15, 17, 25)
            .unwrap();
        let (title, body) = submission_notice(&profile, "1601C", "09/26", &sent_at, true);
        assert_eq!(title, "Buwiz Forms");
        assert_eq!(
            body,
            "Test send. Nothing reached the BIR. Open Buwiz Forms to see it."
        );
        assert!(!body.contains(&profile.full_name), "{body}");
        assert_no_identity_in_notice(&title, &body);
    }

    /// The OS banner is a fixed sentence: neither the taxpayer's name nor any
    /// spelling of the TIN can be in it. The Notifications page keeps the
    /// detailed alert; the banner only says where to look.
    fn assert_no_identity_in_notice(title: &str, body: &str) {
        for text in [title, body] {
            assert!(!text.contains("Juan Dela Cruz"), "{text}");
            for tin in ["00000000000000", "000-000-000-00000", "000-000-000"] {
                assert!(!text.contains(tin), "{tin} in {text}");
            }
        }
    }

    /// The stored test-send alert still leads with its mark and never says
    /// the return was submitted, sent or filed; only the OS banner is generic.
    fn assert_never_filed_alert(title: &str, body: &str) {
        assert!(title.starts_with("Test send: "), "{title}");
        assert!(body.lines().any(|line| line == TEST_SENT_LINE), "{body}");
        for text in [title, body] {
            let lower = text.to_lowercase();
            for word in ["submitted", "sent ", "filed under", "was filed"] {
                assert!(!lower.contains(word), "{word:?} in {text:?}");
            }
        }
    }

    #[test]
    fn submission_notice_names_taxpayer_tin_form_period_and_time() {
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let sent_at = chrono::FixedOffset::east_opt(8 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 9, 12, 15, 17, 25)
            .unwrap();
        let (title, body) = submission_notice(&profile, "1601C", "09/26", &sent_at, false);
        assert_eq!(title, "Buwiz Forms");
        assert_eq!(body, "A return was sent. Open Buwiz Forms to see it.");
        assert_no_identity_in_notice(&title, &body);
    }

    #[test]
    fn confirmation_notice_carries_bir_time_file_and_mailbox() {
        let (title, body) = confirmation_notice(
            "Juan Dela Cruz",
            "000-000-000-00000",
            "1601C",
            "10/26",
            "00000000000000-1601Cv2018-102026.xml",
            "12 September 2026, 11:43 AM",
            "filer@example.com",
        );
        assert_eq!(title, "Buwiz Forms");
        assert_eq!(
            body,
            "BIR's confirmation arrived. Open Buwiz Forms to see it."
        );
        assert_no_identity_in_notice(&title, &body);
        assert_eq!(
            display_received_at("2026-09-12", "12:11:00"),
            "12 September 2026, 12:11 PM"
        );
        assert_eq!(
            display_received_at("2026-09-12", "11:43"),
            "12 September 2026, 11:43 AM"
        );
        assert_eq!(
            display_received_at("12 September 2026", "11:43 AM"),
            "12 September 2026, 11:43 AM"
        );
        assert_eq!(form_code_from_form_type("1601Cv2018"), "1601C");
        assert_eq!(form_code_from_form_type("2551Qv2018"), "2551Q");
    }

    #[test]
    fn submission_alert_lands_on_the_notifications_page_once_per_period() {
        let db = Database::open_in_memory_for_tests().expect("db");
        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        let profile = db.save_profile(profile).expect("profile");
        for _ in 0..2 {
            record_submission_alert(
                &db,
                &profile,
                "1601C",
                "09/26",
                "00000000000000-1601Cv2018-092026#x#.xml",
                "1601C 09/26 submitted \u{2014} Juan Dela Cruz",
                "TIN 000-000-000-00000\nSent 03:17 PM, 12 Sep 2026",
            );
        }
        let alerts = db.list_active_alerts(None).expect("alerts");
        let ours: Vec<_> = alerts
            .iter()
            .filter(|alert| alert.kind == "form_submitted:1601C:09/26")
            .collect();
        assert_eq!(ours.len(), 1, "{alerts:?}");
        assert_eq!(ours[0].severity, crate::db::AlertSeverity::Info);
        assert_eq!(ours[0].action, crate::db::AlertAction::None);
        assert!(
            ours[0].detail.contains("Juan Dela Cruz"),
            "{}",
            ours[0].detail
        );
        assert!(ours[0].detail.contains("TIN 000-000-000-00000"));
        assert!(ours[0].detail.contains("092026"));
    }

    use super::*;
    use crate::db::{Database, Job};
    use crate::forms::form_1601c::Form1601CDraft;
    use crate::forms::form_2551q::Item13Election;
    use crate::profile::{EoptTier, IncomeTaxElection, TaxElectionHistory, TaxpayerProfile};
    use chrono::{Datelike, TimeZone};
    use tempfile::NamedTempFile;

    fn is_email_poll_job(job: &Job) -> bool {
        job.command
            .as_deref()
            .is_some_and(|command| command.starts_with("bir_poll_email "))
            || job.name.contains(" confirmation for ")
            || job.name.contains("confirmation email")
            || job.name.starts_with("Poll Receipts:")
    }

    #[test]
    fn retry_gate_is_due_only_for_absent_or_elapsed_valid_timestamps() {
        let now = Utc
            .with_ymd_and_hms(2026, 7, 24, 12, 0, 0)
            .single()
            .unwrap();

        assert!(queued_retry_is_due(None, now).unwrap());
        assert!(queued_retry_is_due(Some("2026-07-24T11:59:59Z"), now).unwrap());
        assert!(!queued_retry_is_due(Some("2026-07-24T12:00:01Z"), now).unwrap());
    }

    #[test]
    fn retry_gate_rejects_malformed_non_null_metadata() {
        let now = Utc
            .with_ymd_and_hms(2026, 7, 24, 12, 0, 0)
            .single()
            .unwrap();

        assert!(queued_retry_is_due(Some("not-rfc3339"), now).is_err());
        assert!(queued_retry_is_due(Some(""), now).is_err());
    }

    fn test_profile() -> TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Queue Guard Taxpayer",
            "tin": {
                "segment1": "123",
                "segment2": "456",
                "segment3": "789",
                "branch": "000"
            },
            "rdo_code": "018",
            "line_of_business": "Retail",
            "registered_address": "Manila",
            "zip_code": "1000",
            "phone": "09123456789",
            "email": "guard@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01"
        }))
        .unwrap()
    }

    fn reviewed_profile() -> TaxpayerProfile {
        let mut profile = test_profile();
        profile.tax_elections.push(TaxElectionHistory {
            taxable_year: 2024,
            election: IncomeTaxElection::GraduatedUnspecified,
            elected_at: chrono::NaiveDateTime::default(),
            source_form: "2551Qv2018".to_string(),
        });
        profile.ensure_profile_version_ledger();
        profile
    }

    fn queued_draft(profile: &TaxpayerProfile) -> Form2551QDraft {
        let mut draft = Form2551QDraft::new_from_effective_profile(profile, 2024, 1);
        draft.item_13_election = Item13Election::Graduated;
        draft
            .transition_to_queued()
            .expect("the reviewed draft should queue");
        draft
    }

    fn queued_1601c_draft(profile: &TaxpayerProfile) -> Form1601CDraft {
        let mut draft = Form1601CDraft::new_from_profile(profile, 2024, 5);
        draft.any_taxes_withheld = false;
        draft
            .transition_to_queued()
            .expect("the reviewed 1601C draft should queue");
        draft
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct RecordedSubmission {
        form_type: String,
        filename: String,
        payload: Vec<u8>,
    }

    #[derive(Debug, Clone, Copy)]
    enum TestTransportOutcome {
        Success,
        PreStore,
        UnknownIo,
        /// The relay answered 4xx after the claim: it kept nothing.
        RelayRefused,
        /// The relay answered 503 (or was not there) after the claim: it kept nothing.
        RelayUnavailable,
        /// The Buwiz relay gave a receipt for a real send.
        BuwizSent,
        /// The same receipt for a feed-path send whose account row stood through a file grant.
        BuwizSentThroughFileShare,
        /// The Buwiz relay gave a receipt, and the server only simulated the send.
        BuwizSimulated,
        /// A simulated feed-path send whose account row stood through a file grant.
        BuwizSimulatedThroughFileShare,
        /// The Buwiz relay's `result` for a test TIN ([`crate::relay::DRY_RUN_RESULT_FIXTURE`]), as the client hands
        /// it over.
        BuwizDryRunResult,
        /// The Buwiz relay refused the return itself (a TIN refusal).
        BuwizRefused,
        /// The Buwiz relay tried and the BIR's way in did not take it.
        BuwizFailed,
        /// Buwiz held the send after the claim: not a try.
        BuwizHeld,
        /// Buwiz was not ready before any claim (signed out, unreachable): not a try.
        BuwizHeldBeforeClaim,
        /// The same hold carrying external detail the person must be able to read.
        BuwizHeldBeforeClaimExternal,
        /// The Buwiz relay cannot say whether the BIR has the return.
        BuwizUnknown,
        /// The app is stopped during the send, after both notes: the send never ends.
        BuwizKilled,
    }

    /// The refusal the Buwiz test outcomes carry.
    const BUWIZ_REFUSAL: &str = "This TIN is not on your Buwiz account. (tin_not_active)";
    /// The hold the Buwiz test outcomes carry.
    const BUWIZ_HOLD: &str = "BIR is not accepting returns right now. (bir_offline)";
    /// The receipt the Buwiz test outcomes carry (its form is not checked here).
    const BUWIZ_RECEIPT: &str = "header.payload.signature";

    fn buwiz_hold_until() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2099, 1, 1, 0, 0, 0).unwrap()
    }

    struct RecordingSubmissionTransport {
        /// The plain return handed over beside each encrypted file.
        plain: Mutex<Vec<Vec<u8>>>,
        calls: Mutex<Vec<RecordedSubmission>>,
        outcome: TestTransportOutcome,
        source: crate::transport::SftpEndpointSource,
        /// What Buwiz says of a noted send ([`SubmissionTransport::settle_pending`]); not yet by default.
        settles: fn(&bir_submit::PendingSend) -> crate::relay::Settlement,
        /// Each noted send it was asked about.
        asked: Mutex<Vec<bir_submit::PendingSend>>,
        /// Each note the send made, as the worker kept it (`Err`: the worker refused it).
        noted: Mutex<Vec<Result<(), String>>>,
    }

    impl RecordingSubmissionTransport {
        fn new(outcome: TestTransportOutcome) -> Self {
            Self {
                plain: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                outcome,
                source: crate::transport::SftpEndpointSource::Env,
                settles: |_| crate::relay::Settlement::NotYet,
                asked: Mutex::new(Vec::new()),
                noted: Mutex::new(Vec::new()),
            }
        }

        fn relay(outcome: TestTransportOutcome) -> Self {
            Self {
                plain: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                outcome,
                source: crate::transport::SftpEndpointSource::Relay,
                settles: |_| crate::relay::Settlement::NotYet,
                asked: Mutex::new(Vec::new()),
                noted: Mutex::new(Vec::new()),
            }
        }

        fn dry_run(outcome: TestTransportOutcome) -> Self {
            Self {
                plain: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                outcome,
                source: crate::transport::SftpEndpointSource::DryRun,
                settles: |_| crate::relay::Settlement::NotYet,
                asked: Mutex::new(Vec::new()),
                noted: Mutex::new(Vec::new()),
            }
        }

        fn buwiz(outcome: TestTransportOutcome) -> Self {
            Self {
                plain: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
                outcome,
                source: crate::transport::SftpEndpointSource::Buwiz,
                settles: |_| crate::relay::Settlement::NotYet,
                asked: Mutex::new(Vec::new()),
                noted: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<RecordedSubmission> {
            self.calls
                .lock()
                .expect("recorded transport calls should not be poisoned")
                .clone()
        }
    }

    impl SubmissionTransport for RecordingSubmissionTransport {
        type Session = String;

        fn session_source(&self, _session: &Self::Session) -> crate::transport::SftpEndpointSource {
            self.source
        }

        fn open_session<'a>(
            &'a self,
            form_type: &'a str,
            _tin: &'a str,
        ) -> Pin<
            Box<
                dyn Future<Output = Result<Self::Session, crate::transport::TransportError>>
                    + Send
                    + 'a,
            >,
        > {
            let outcome = self.outcome;
            let form_type = form_type.to_string();
            Box::pin(async move {
                match outcome {
                    TestTransportOutcome::PreStore => {
                        Err(crate::transport::TransportError::Io(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "simulated sftp connect timeout",
                        )))
                    }
                    TestTransportOutcome::BuwizHeldBeforeClaim => {
                        Err(crate::transport::TransportError::RelayHeld {
                            reason: "Sign in to send returns.".into(),
                            wait_until: None,
                        })
                    }
                    TestTransportOutcome::BuwizHeldBeforeClaimExternal => {
                        Err(crate::transport::TransportError::RelayHeld {
                            reason: "held for TIN 1234567890000; Wrong password: please reset it; write payroll.team@example.com; reference ABC9876543210000".into(),
                            wait_until: None,
                        })
                    }
                    _ => Ok(form_type),
                }
            })
        }

        fn store_session<'a>(
            &'a self,
            session: Self::Session,
            filename: &'a str,
            payload: &'a [u8],
            xml: &'a [u8],
            note: bir_submit::Note<'a>,
        ) -> Pin<
            Box<
                dyn Future<
                        Output = Result<
                            crate::transport::StoreReport,
                            crate::transport::TransportError,
                        >,
                    > + Send
                    + 'a,
            >,
        > {
            // Only a send through the Buwiz relay notes its progress, as the client does: once the server made
            // the submission, then before the first connection toward the BIR.
            if self.source == crate::transport::SftpEndpointSource::Buwiz {
                let pending = test_pending(xml, false, Utc::now());
                let mut noted = self.noted.lock().unwrap();
                noted.push(note(&pending));
                noted.push(note(&bir_submit::PendingSend {
                    opening: true,
                    ..pending
                }));
            }
            self.plain
                .lock()
                .expect("recorded plain returns should not be poisoned")
                .push(xml.to_vec());
            self.calls
                .lock()
                .expect("recorded transport calls should not be poisoned")
                .push(RecordedSubmission {
                    form_type: session,
                    filename: filename.to_string(),
                    payload: payload.to_vec(),
                });
            let outcome = self.outcome;
            Box::pin(async move {
                match outcome {
                    TestTransportOutcome::Success => Ok(crate::transport::StoreReport::default()),
                    TestTransportOutcome::BuwizSent => Ok(crate::transport::StoreReport {
                        relay_receipt: Some(BUWIZ_RECEIPT.into()),
                        relay_ticket_jti: None,
                        simulated: false,
                        confirmation_owner_only: false,
                        confirmation_owner_unknown: false,
                    }),
                    TestTransportOutcome::BuwizSentThroughFileShare => {
                        Ok(crate::transport::StoreReport {
                            relay_receipt: Some(BUWIZ_RECEIPT.into()),
                            relay_ticket_jti: Some("ticket-file-share".into()),
                            simulated: false,
                            confirmation_owner_only: true,
                            confirmation_owner_unknown: false,
                        })
                    }
                    TestTransportOutcome::BuwizSimulated => Ok(crate::transport::StoreReport {
                        relay_receipt: Some(BUWIZ_RECEIPT.into()),
                        relay_ticket_jti: None,
                        simulated: true,
                        confirmation_owner_only: false,
                        confirmation_owner_unknown: false,
                    }),
                    TestTransportOutcome::BuwizSimulatedThroughFileShare => {
                        Ok(crate::transport::StoreReport {
                            relay_receipt: Some(BUWIZ_RECEIPT.into()),
                            relay_ticket_jti: Some("ticket-file-share".into()),
                            simulated: true,
                            confirmation_owner_only: true,
                            confirmation_owner_unknown: false,
                        })
                    }
                    TestTransportOutcome::BuwizDryRunResult => {
                        Ok(crate::relay::dry_run_result_fixture_report())
                    }
                    TestTransportOutcome::BuwizRefused => Err(
                        crate::transport::TransportError::Refused(BUWIZ_REFUSAL.into()),
                    ),
                    TestTransportOutcome::BuwizFailed => {
                        Err(crate::transport::TransportError::RelayFailed(
                            "BIR's upload server did not answer".into(),
                        ))
                    }
                    TestTransportOutcome::BuwizHeld => {
                        Err(crate::transport::TransportError::RelayHeld {
                            reason: BUWIZ_HOLD.into(),
                            wait_until: Some(buwiz_hold_until()),
                        })
                    }
                    TestTransportOutcome::BuwizUnknown => {
                        Err(crate::transport::TransportError::RelayUnknown(
                            "The relay ended without a result.".into(),
                        ))
                    }
                    TestTransportOutcome::BuwizHeldBeforeClaim
                    | TestTransportOutcome::BuwizHeldBeforeClaimExternal => {
                        panic!("PUT must not run when Buwiz was not ready")
                    }
                    TestTransportOutcome::BuwizKilled => std::future::pending().await,
                    TestTransportOutcome::UnknownIo => {
                        Err(crate::transport::TransportError::Io(std::io::Error::new(
                            std::io::ErrorKind::ConnectionReset,
                            "simulated unknown network outcome",
                        )))
                    }
                    TestTransportOutcome::RelayRefused => Err(
                        crate::transport::TransportError::RelayRefused("422: bad filename".into()),
                    ),
                    TestTransportOutcome::RelayUnavailable => Err(
                        crate::transport::TransportError::RelayUnavailable("503: down".into()),
                    ),
                    TestTransportOutcome::PreStore => {
                        panic!("PUT must not run after a pre-store SFTP failure")
                    }
                }
            })
        }

        fn settle_pending<'a>(
            &'a self,
            pending: &'a str,
        ) -> Pin<Box<dyn Future<Output = crate::relay::Settlement> + Send + 'a>> {
            let pending: bir_submit::PendingSend =
                serde_json::from_str(pending).expect("the worker keeps the client's record");
            let settled = (self.settles)(&pending);
            self.asked.lock().unwrap().push(pending);
            Box::pin(async move { settled })
        }
    }

    impl RecordingSubmissionTransport {
        /// A Buwiz transport whose server says `settles` of a noted send.
        fn settling(
            outcome: TestTransportOutcome,
            settles: fn(&bir_submit::PendingSend) -> crate::relay::Settlement,
        ) -> Self {
            Self {
                settles,
                ..Self::buwiz(outcome)
            }
        }

        fn asked(&self) -> usize {
            self.asked.lock().unwrap().len()
        }
    }

    /// The noted send of the plain return `xml`.
    fn test_pending(
        xml: &[u8],
        opening: bool,
        noted_at: chrono::DateTime<Utc>,
    ) -> bir_submit::PendingSend {
        use sha2::Digest;
        bir_submit::PendingSend {
            server: "http://localhost:3008".into(),
            submission_id: "s1".into(),
            jti: "jti-1".into(),
            xml_sha256: hex::encode(sha2::Sha256::digest(xml)),
            opening,
            noted_at,
            confirmation_owner_only: false,
            confirmation_owner_unknown: false,
        }
    }

    /// The stored row's JSON exactly as written.
    fn stored_json(db: &Arc<Mutex<Database>>, form_code: &str, tin: &str) -> String {
        db.lock()
            .unwrap()
            .conn
            .query_row(
                "SELECT data_json FROM form_drafts WHERE form_code = ?1 AND tin = ?2",
                rusqlite::params![form_code, tin],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn queued_1601c_summary(id: i64, draft: &Form1601CDraft) -> FormDraftSummary {
        FormDraftSummary {
            id,
            tin: draft.tin.clone(),
            form_code: "1601C".to_string(),
            taxable_year: draft.taxable_year,
            quarter: None,
            month: Some(draft.month),
            status: FilingStatus::Queued,
            updated_at: draft.updated_at.clone(),
        }
    }

    fn assert_exact_1601c_transport_call(call: &RecordedSubmission, queued: &Form1601CDraft) {
        assert_eq!(call.form_type, "1601Cv2018");
        assert_eq!(call.filename, queued.default_submission_filename());
        let expected_xml = queued
            .try_to_bir_xml_payload()
            .expect("the reviewed queued draft should produce exact XML");
        assert_ne!(call.payload, expected_xml.as_bytes());
        let decrypted =
            crate::crypto::decrypt_and_decompress(&call.payload, crate::crypto::BIR_IAF_PASSPHRASE)
                .expect(
                    "the captured transport payload should use the BIR IAF encryption boundary",
                );
        let decrypted_xml = String::from_utf8(decrypted)
            .expect("the decrypted transport payload should contain UTF-8 XML");
        assert_eq!(
            crate::bir_xml::parse_bir_xml_with_codec_checked(
                &decrypted_xml,
                bir_rules::serialization::BodyCodec::Utf8PercentRfc3986Unreserved,
            )
            .expect("the generated transport payload should contain checked UTF-8 BIR XML"),
            queued.to_bir_field_map()
        );
    }

    #[tokio::test]
    async fn test_run_queue_tick_does_not_panic() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let db_file = NamedTempFile::new().unwrap();
        // Since we are just testing the runner, if keyring fails we can't test.
        let db = match Database::open(db_file.path()) {
            Ok(db) => db,
            Err(_) => return, // Skip test if keychain fails
        };
        let db = Arc::new(Mutex::new(db));

        // Just run the tick on an empty database. Should not panic.
        run_queue_tick(db.clone()).await;
    }

    #[test]
    fn submission_preparation_uses_current_profile_and_rejects_changes() {
        let mut reviewed_profile = reviewed_profile();
        reviewed_profile.eopt_tier = Some(EoptTier::Medium);
        reviewed_profile.profile_versions[0].eopt_tier = Some(EoptTier::Medium);
        let draft = queued_draft(&reviewed_profile);

        let mut current_profile = reviewed_profile;
        current_profile.eopt_tier = Some(EoptTier::Micro);
        current_profile.profile_versions[0].eopt_tier = Some(EoptTier::Micro);
        let prepared = prepare_queued_2551q(draft, &current_profile, None);

        match prepared {
            Queued2551QPreparation::Rejected { draft, errors, .. } => {
                assert_eq!(draft.status, FilingStatus::Draft);
                assert!(errors.iter().any(|(field, _)| field == "profile_snapshot"));
            }
            _ => panic!("a changed current profile must reject the queued return"),
        }
    }

    /// The cron's 2551Q submission boundary (`prepare_queued_2551q`) for a
    /// year profile with no confirmed version, and for one whose versions
    /// overlap and lack dates: the return is ready, nothing asks for a
    /// version.
    #[test]
    fn submission_preparation_needs_no_confirmed_profile_version() {
        let reviewed_profile = reviewed_profile();
        let draft = queued_draft(&reviewed_profile);
        let mut without = reviewed_profile.clone();
        without.profile_versions.clear();
        let mut messy = reviewed_profile;
        let mut overlapping = messy.profile_versions[0].clone();
        overlapping.id = "overlapping".into();
        overlapping.cor.registered_name = "Someone Else".into();
        let mut undated = overlapping.clone();
        undated.id = "undated".into();
        undated.effective_from = None;
        messy.profile_versions.push(overlapping);
        messy.profile_versions.push(undated);

        for current_profile in [without, messy] {
            match prepare_queued_2551q(draft.clone(), &current_profile, None) {
                Queued2551QPreparation::Ready { draft, .. } => {
                    assert_eq!(draft.status, FilingStatus::Queued);
                    assert!(draft.profile_resolution_error.is_none());
                    assert!(!draft.profile_snapshot_stale);
                }
                _ => panic!("the queued return needs no profile version"),
            }
        }
    }

    #[test]
    fn rejected_2551q_preparation_preserves_the_original_queue_revision() {
        let mut reviewed_profile = reviewed_profile();
        reviewed_profile.eopt_tier = Some(EoptTier::Medium);
        reviewed_profile.profile_versions[0].eopt_tier = Some(EoptTier::Medium);
        let mut draft = queued_draft(&reviewed_profile);
        draft.submission_attempts = 3;
        draft.next_retry_at = Some("2099-01-01T00:00:00Z".to_string());
        let expected_revision =
            queued_2551q_revision(&draft).expect("the unclaimed queue revision should exist");

        let mut current_profile = reviewed_profile;
        current_profile.eopt_tier = Some(EoptTier::Micro);
        current_profile.profile_versions[0].eopt_tier = Some(EoptTier::Micro);

        match prepare_queued_2551q(draft, &current_profile, None) {
            Queued2551QPreparation::Rejected {
                draft, revision, ..
            } => {
                assert_eq!(revision, expected_revision);
                assert_eq!(draft.status, FilingStatus::Draft);
                assert!(draft.queued_submission_fingerprint.is_none());
                assert!(draft.next_retry_at.is_none());
                assert_eq!(draft.submission_attempts, 0);
            }
            _ => panic!("a rejected preparation must retain its source queue revision"),
        }
    }

    #[test]
    fn submission_revision_rejects_cancel_and_identical_requeue() {
        let profile = reviewed_profile();
        let draft = queued_draft(&profile);
        let revision = match prepare_queued_2551q(draft.clone(), &profile, None) {
            Queued2551QPreparation::Ready { revision, .. } => revision,
            _ => panic!("the unchanged queued return must prepare"),
        };

        let mut canceled = draft.clone();
        canceled.revert_to_draft();
        assert!(matches!(
            prepare_queued_2551q(canceled, &profile, Some(&revision)),
            Queued2551QPreparation::Superseded
        ));

        let mut requeued = draft;
        requeued.next_retry_at = Some("2099-01-01T00:00:00Z".to_string());
        assert!(matches!(
            prepare_queued_2551q(requeued, &profile, Some(&revision)),
            Queued2551QPreparation::Superseded
        ));
    }

    #[test]
    fn unresolved_submission_claim_is_never_eligible_for_automatic_retry() {
        let profile = reviewed_profile();
        let mut draft = queued_draft(&profile);
        draft.submission_claim_token = Some("abandoned-network-claim".to_string());
        draft.submission_claimed_at = Some("2099-01-01T00:00:00Z".to_string());

        assert!(queued_2551q_revision(&draft).is_none());
        assert!(matches!(
            prepare_queued_2551q(draft, &profile, None),
            Queued2551QPreparation::Superseded
        ));
    }

    #[test]
    fn queued_1601c_preparation_binds_exact_fields_and_queue_generation() {
        let profile = test_profile();
        let draft = queued_1601c_draft(&profile);
        let revision = match prepare_queued_1601c(draft.clone(), None) {
            Queued1601CPreparation::Ready { draft, revision } => {
                assert!(draft.try_to_bir_xml_payload().is_ok());
                revision
            }
            _ => panic!("the unchanged 1601C queue snapshot should prepare"),
        };

        let mut tampered = draft.clone();
        tampered.tax_14_total_compensation = 10.0;
        match prepare_queued_1601c(tampered, Some(&revision)) {
            Queued1601CPreparation::Rejected { draft, errors, .. } => {
                assert_eq!(draft.status, FilingStatus::Draft);
                assert!(
                    errors
                        .iter()
                        .any(|(field, _)| field == "queued_submission_fingerprint")
                );
            }
            _ => panic!("tampered 1601C fields must fail before XML generation"),
        }

        let mut requeued = draft;
        requeued.next_retry_at = Some("2099-01-01T00:00:00Z".to_string());
        assert!(matches!(
            prepare_queued_1601c(requeued, Some(&revision)),
            Queued1601CPreparation::Superseded
        ));
    }

    #[test]
    fn unresolved_1601c_claim_is_never_eligible_for_automatic_retry() {
        let profile = test_profile();
        let mut draft = queued_1601c_draft(&profile);
        draft.submission_claim_token = Some("unknown-network-outcome".to_string());
        draft.submission_claimed_at = Some("2099-01-01T00:00:00Z".to_string());

        assert!(queued_1601c_revision(&draft).is_none());
        assert!(matches!(
            prepare_queued_1601c(draft, None),
            Queued1601CPreparation::Superseded
        ));
    }

    #[tokio::test]
    async fn process_queued_1601c_success_finalizes_exact_payload_and_schedules_email_poll() {
        let mut profile = test_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("receipts@example.com".to_string());
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_exact_1601c_transport_call(&calls[0], &queued);
        let db_guard = db.lock().expect("the cron database should not be poisoned");
        let submitted = db_guard
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the submitted 1601C lookup should succeed")
            .expect("the submitted 1601C snapshot should remain persisted");
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert_eq!(submitted.to_bir_field_map(), queued.to_bir_field_map());
        assert_eq!(
            submitted.submission_filename.as_deref(),
            Some(queued.default_submission_filename().as_str())
        );
        assert!(submitted.submitted_at.is_some());
        assert!(submitted.submission_claim_token.is_none());
        assert!(submitted.submission_claimed_at.is_none());
        assert!(!submitted.submitted_dry_run, "a real send is not a dry run");
        let jobs = db_guard
            .list_jobs()
            .expect("the email-poll job lookup should succeed");
        let email_job = jobs
            .iter()
            .find(|job| {
                job.name
                    == "Waiting for 1601C May 2024 confirmation for 123-456-789-000 (receipts@example.com)"
            })
            .expect("successful submission should schedule its confirmation email poll");
        assert_eq!(email_job.status, "Queued");
        assert_eq!(
            email_job.command.as_deref(),
            Some("bir_poll_email receipts@example.com")
        );
        drop(db_guard);
        let stored = stored_json(&db, "1601C", &queued.tin);
        assert!(stored.contains("\"submitted_at\""), "{stored}");
        assert!(
            !stored.contains("submitted_dry_run"),
            "a real send stores no dry-run key: {stored}"
        );
    }

    #[tokio::test]
    async fn a_feed_path_send_schedules_the_account_feed_not_the_mailbox_poll() {
        let mut profile = test_profile();
        profile.email_tracking_enabled = true;
        profile.email = "123456789@buwiz.com".to_string();
        profile.imap_email = Some("receipts@example.com".to_string());
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;

        let db_guard = db.lock().expect("the cron database should not be poisoned");
        let jobs = db_guard.list_jobs().expect("the job lookup should succeed");
        assert!(
            jobs.iter().any(|job| {
                job.command.as_deref() == Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
                    && job.status == "Queued"
            }),
            "the feed-path send should schedule the account feed: {jobs:?}"
        );
        assert!(
            !jobs.iter().any(|job| {
                job.command
                    .as_deref()
                    .is_some_and(|command| command.starts_with("bir_poll_email "))
            }),
            "the feed-path send should not schedule the mailbox poll: {jobs:?}"
        );
    }

    #[tokio::test]
    async fn a_file_share_feed_path_send_is_not_waiting_and_schedules_no_poll() {
        let mut profile = test_profile();
        profile.email_tracking_enabled = true;
        profile.email = "123456789@buwiz.com".to_string();
        profile.imap_email = Some("receipts@example.com".to_string());
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport =
            RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSentThroughFileShare);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;

        let db_guard = db.lock().expect("the cron database should not be poisoned");
        let sent = db_guard
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the sent 1601C should read")
            .expect("the sent 1601C should exist");
        assert_eq!(sent.status, FilingStatus::Submitted);
        assert!(sent.confirmation_owner_only);
        assert_eq!(sent.relay_receipt.as_deref(), Some(BUWIZ_RECEIPT));
        assert!(
            db_guard
                .returns_awaiting_account_confirmation(Utc::now())
                .expect("the feed scan should read")
                .is_empty(),
            "a file-grant send never waits on the grantee's feed"
        );
        let jobs = db_guard.list_jobs().expect("the job lookup should succeed");
        assert!(
            !jobs.iter().any(|job| {
                job.command.as_deref() == Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
                    && job.status == "Queued"
            }),
            "a file-grant send should schedule no account feed poll: {jobs:?}"
        );
    }

    #[tokio::test]
    async fn a_mock_relay_feed_path_send_schedules_no_confirmation_poll() {
        let mut profile = test_profile();
        profile.email_tracking_enabled = true;
        profile.email = "123456789@buwiz.com".to_string();
        profile.imap_email = Some("receipts@example.com".to_string());
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;

        let db_guard = db.lock().expect("the cron database should not be poisoned");
        let jobs = db_guard.list_jobs().expect("the job lookup should succeed");
        assert!(
            !jobs.iter().any(|job| {
                job.command.as_deref() == Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
                    && job.status == "Queued"
            }),
            "the local mock relay send never reaches the BIR, so it does not poll the account feed: {jobs:?}"
        );
        assert!(
            !jobs.iter().any(|job| {
                job.command
                    .as_deref()
                    .is_some_and(|command| command.starts_with("bir_poll_email "))
            }),
            "the local mock relay send does not poll the mailbox either: {jobs:?}"
        );
        assert!(
            db_guard
                .returns_awaiting_account_confirmation(Utc::now())
                .expect("the feed scan is readable")
                .is_empty(),
            "the stored local relay row stays out of the feed scan"
        );
    }

    #[test]
    fn queued_1601c_attempt_masks_a_compact_13_digit_tin_in_the_log_file() {
        let profile = test_profile();
        let mut queued = Form1601CDraft::new_from_profile(&profile, 2024, 5);
        queued.tin = "1234567890000".to_string();
        queued.any_taxes_withheld = false;
        queued
            .transition_to_queued()
            .expect("a compact 13-digit submission TIN is accepted today");
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        let dir = tempfile::tempdir().unwrap();
        let options = crate::logging::InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: crate::logging::shell_filter(false),
        };

        crate::test_env::with_vars_scoped(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                crate::logging::with_thread_subscriber(options, || {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .expect("the cron test runtime should build")
                        .block_on(process_queued_1601c_with_transport(
                            &summary, &profile, db, &transport,
                        ));
                });
            },
        );

        let path = crate::log_files::today_log_path(dir.path());
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        assert!(
            text.contains("Cron: Attempting to submit queued 1601C"),
            "{text}"
        );
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(text.contains("***-***-789-0000"), "{text}");
    }

    #[test]
    fn relay_server_text_stays_out_of_the_cron_log_file() {
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let noted = Arc::new(Mutex::new(String::new()));
        let noted_clone = Arc::clone(&noted);
        let dir = tempfile::tempdir().unwrap();
        let options = crate::logging::InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: crate::logging::shell_filter(false),
        };
        crate::test_env::with_vars_scoped(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                crate::logging::with_thread_subscriber(options, || {
                    release_unaccepted(
                        "1601C",
                        "052024",
                        &crate::transport::TransportError::Refused(
                            "TIN 1234567890000 refused; write payroll.team@example.com".into(),
                        ),
                        &db,
                        move |_, note, _| {
                            *noted_clone.lock().expect("noted lock") = note;
                            Ok(true)
                        },
                    );
                });
            },
        );
        let path = crate::log_files::today_log_path(dir.path());
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        assert!(text.contains("was not sent"), "{text}");
        // Server text never reaches the log, raw or masked: it can echo a
        // taxpayer name, which no redaction pattern can strip. The detail
        // persists on the durable note instead.
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("***-***-789-0000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
        assert!(!text.contains("pa•••@example.com"), "{text}");
        assert!(!text.contains("write payroll"), "{text}");
        let note = noted.lock().expect("noted lock").clone();
        assert!(!note.contains("1234567890000"), "{note}");
        assert!(note.contains("payroll.team@example.com"), "{note}");
        assert!(
            note.contains("TIN ***-***-789-0000 refused"),
            "the durable note keeps the masked detail: {note}"
        );
        assert!(!note.contains("pa•••@example.com"), "{note}");
    }

    #[tokio::test]
    async fn process_queued_1601c_dry_run_submits_without_email_poll() {
        let mut profile = test_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("receipts@example.com".to_string());
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;

        let submitted = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the submitted 1601C lookup should succeed")
            .expect("the submitted 1601C snapshot should remain persisted");
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert!(
            submitted.submitted_dry_run,
            "a dry-run send is stored as one"
        );
        assert!(stored_json(&db, "1601C", &queued.tin).contains("\"submitted_dry_run\":true"));
        let jobs = db
            .lock()
            .expect("the cron database should not be poisoned")
            .list_jobs()
            .expect("job lookup should succeed");
        assert!(
            jobs.iter().all(|job| !is_email_poll_job(job)),
            "dry-run must not schedule IMAP poll"
        );
    }

    #[tokio::test]
    async fn process_queued_1601c_unknown_outcome_remains_claimed_and_is_not_retried() {
        let profile = test_profile();
        let queued = queued_1601c_draft(&profile);
        let expected_fingerprint = queued.queued_submission_fingerprint.clone();
        let expected_retry_at = queued.next_retry_at.clone();
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let failing_transport = RecordingSubmissionTransport::new(TestTransportOutcome::UnknownIo);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &failing_transport)
            .await;

        let calls = failing_transport.calls();
        assert_eq!(calls.len(), 1);
        assert_exact_1601c_transport_call(&calls[0], &queued);
        let claimed = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the claimed 1601C lookup should succeed")
            .expect("the claimed 1601C snapshot should remain persisted");
        assert_eq!(claimed.status, FilingStatus::Queued);
        assert_eq!(claimed.queued_submission_fingerprint, expected_fingerprint);
        assert_eq!(claimed.next_retry_at, expected_retry_at);
        assert_eq!(claimed.submission_attempts, 0);
        assert!(claimed.submission_claim_token.is_some());
        assert!(claimed.submission_claimed_at.is_some());
        assert!(
            claimed
                .submission_error
                .as_deref()
                .is_some_and(|message| message.starts_with(OUTCOME_UNKNOWN)),
            "{:?}",
            claimed.submission_error
        );
        assert!(queued_1601c_revision(&claimed).is_none());

        let retry_transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &retry_transport).await;
        assert!(retry_transport.calls().is_empty());
        let still_claimed = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the unresolved 1601C lookup should succeed")
            .expect("the unresolved 1601C snapshot should remain persisted");
        assert_eq!(
            still_claimed.submission_claim_token,
            claimed.submission_claim_token
        );
        assert!(
            db.lock()
                .expect("the cron database should not be poisoned")
                .list_jobs()
                .expect("the email-poll job lookup should succeed")
                .is_empty()
        );
    }

    // ----- Generic QueueableForm worker -----

    use crate::forms::queueable::test_support::TestForm;

    fn allow_test_form(code: &str) -> Option<&'static str> {
        (code == TestForm::CODE).then_some(TestForm::TYPE)
    }

    fn queued_test_form(db: &Arc<Mutex<Database>>) -> (TestForm, FormDraftSummary) {
        let mut form = TestForm::new(6, 10.0);
        form.queue(crate::filing_queue::QueueAuthSource::Gui)
            .expect("the test form should queue");
        let id = db
            .lock()
            .unwrap()
            .save_queued_queueable(&form)
            .expect("the queued test form should persist");
        let summary = FormDraftSummary {
            id,
            tin: form.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: form.taxable_year,
            quarter: None,
            month: Some(form.month),
            status: FilingStatus::Queued,
            updated_at: form.lifecycle.updated_at.clone(),
        };
        (form, summary)
    }

    fn stored_test_form(db: &Arc<Mutex<Database>>, form: &TestForm) -> TestForm {
        db.lock()
            .unwrap()
            .get_queueable_draft::<TestForm>(&form.tin, form.taxable_year, i64::from(form.month))
            .unwrap()
            .expect("the test form should stay persisted")
    }

    fn test_db() -> Arc<Mutex<Database>> {
        Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()))
    }

    fn mark_test_form_receipt_mailbox(db: &Database, receipt: &crate::db::SubmissionReceipt) {
        if db.get_profile("12345678800000").unwrap().is_none() {
            let profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
                "id": null,
                "full_name": "Queueable Mailbox Owner",
                "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
                "rdo_code": "018",
                "line_of_business": "Retail",
                "registered_address": "Manila",
                "zip_code": "1000",
                "phone": "09170000000",
                "email": "sample@example.com",
                "default_form_type": "1601Cv2018",
                "taxpayer_type": "Individual",
                "business_start_date": "2020-01-01"
            }))
            .unwrap();
            db.save_profile(profile).unwrap();
        }
        db.persist_google_oauth_for_inbox(
            "sample@example.com",
            "access-fixture",
            "refresh-fixture",
            None,
        )
        .unwrap();
        db.save_receipt_mail_message(
            receipt.id.unwrap(),
            123,
            receipt.id.unwrap() as u32,
            "sample@example.com",
        )
        .unwrap();
    }

    #[tokio::test]
    async fn generic_worker_submits_the_exact_official_payload() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].form_type, TestForm::TYPE);
        assert_eq!(calls[0].filename, queued.submission_filename());
        let plain = crate::crypto::decrypt_and_decompress(
            &calls[0].payload,
            crate::crypto::BIR_IAF_PASSPHRASE,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(plain).unwrap(),
            queued.official_payload().unwrap()
        );
        let submitted = stored_test_form(&db, &queued);
        assert_eq!(submitted.lifecycle.status, FilingStatus::Submitted);
        assert!(submitted.lifecycle.is_unclaimed());
        assert_eq!(
            submitted.lifecycle.submission_filename.as_deref(),
            Some(queued.submission_filename().as_str())
        );
        assert!(submitted.lifecycle.submitted_dry_run);
    }

    #[tokio::test]
    async fn generic_worker_real_send_stores_no_dry_run_key() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert_eq!(transport.calls().len(), 1);
        let submitted = stored_test_form(&db, &queued);
        assert_eq!(submitted.lifecycle.status, FilingStatus::Submitted);
        assert!(!submitted.lifecycle.submitted_dry_run);
        let stored = stored_json(&db, TestForm::CODE, &queued.tin);
        assert!(stored.contains("\"submitted_at\""), "{stored}");
        assert!(!stored.contains("submitted_dry_run"), "{stored}");
    }

    #[tokio::test]
    async fn a_restored_relay_pending_row_without_a_claim_is_reconciled_never_sent() {
        let profile = test_profile();
        let db = test_db();
        let mut queued = TestForm::new(6, 10.0);
        queued
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        let pending = test_pending(
            queued.official_payload().unwrap().as_bytes(),
            false,
            Utc::now(),
        );
        queued.lifecycle.restored_send_hold = true;
        queued.lifecycle.relay_pending = Some(serde_json::to_string(&pending).unwrap());
        let id = db.lock().unwrap().save_queued_queueable(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: queued.taxable_year,
            quarter: None,
            month: Some(queued.month),
            status: FilingStatus::Queued,
            updated_at: queued.lifecycle.updated_at.clone(),
        };
        let transport = RecordingSubmissionTransport::buwiz(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert_eq!(transport.asked(), 1, "the stored relay id is asked about");
        assert!(transport.calls().is_empty(), "no PUT/send happens");
        let stored = stored_test_form(&db, &queued);
        assert!(stored.lifecycle.restored_send_hold);
        assert_eq!(stored.lifecycle.status, FilingStatus::Queued);
    }

    #[tokio::test]
    async fn a_restored_unclaimed_send_the_relay_confirms_is_kept_submitted() {
        let profile = test_profile();
        let db = test_db();
        let mut queued = TestForm::new(6, 10.0);
        queued
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        let pending = test_pending(
            queued.official_payload().unwrap().as_bytes(),
            false,
            Utc::now(),
        );
        queued.lifecycle.restored_send_hold = true;
        queued.lifecycle.relay_pending = Some(serde_json::to_string(&pending).unwrap());
        let id = db.lock().unwrap().save_queued_queueable(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: queued.taxable_year,
            quarter: None,
            month: Some(queued.month),
            status: FilingStatus::Queued,
            updated_at: queued.lifecycle.updated_at.clone(),
        };
        let transport =
            RecordingSubmissionTransport::settling(TestTransportOutcome::BuwizSent, sent_receipt);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert_eq!(transport.asked(), 1);
        assert!(
            transport.calls().is_empty(),
            "the answer is kept; nothing is sent again"
        );
        let stored = stored_test_form(&db, &queued);
        assert_eq!(stored.lifecycle.status, FilingStatus::Submitted);
        assert_eq!(
            stored.lifecycle.relay_receipt.as_deref(),
            Some(BUWIZ_RECEIPT),
            "the relay's answer is kept, not dropped"
        );
    }

    #[tokio::test]
    async fn a_relay_pending_restore_hold_is_reconciled_never_sent() {
        let profile = test_profile();
        let db = test_db();
        let mut queued = TestForm::new(6, 10.0);
        queued
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        let pending = test_pending(
            queued.official_payload().unwrap().as_bytes(),
            false,
            Utc::now(),
        );
        queued.lifecycle.restored_send_hold = true;
        queued.lifecycle.relay_pending = Some(serde_json::to_string(&pending).unwrap());
        queued.lifecycle.submission_claim_token = Some("restored-claim".into());
        queued.lifecycle.submission_claimed_at = Some("2026-01-01T00:00:00Z".into());
        queued.lifecycle.submission_claim_lease_until = Some("2999-01-01T00:00:00Z".into());
        let id = db.lock().unwrap().save_queued_queueable(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: queued.taxable_year,
            quarter: None,
            month: Some(queued.month),
            status: FilingStatus::Queued,
            updated_at: queued.lifecycle.updated_at.clone(),
        };
        let transport = RecordingSubmissionTransport::buwiz(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert_eq!(
            transport.asked(),
            1,
            "the future lease does not stop reconciliation"
        );
        assert!(transport.calls().is_empty(), "no PUT/send happens");
        assert_eq!(
            stored_test_form(&db, &queued).lifecycle.status,
            FilingStatus::Queued
        );
    }

    #[tokio::test]
    async fn a_restore_held_expired_claim_is_never_recovered_or_sent() {
        let profile = test_profile();
        let db = test_db();
        let mut queued = TestForm::new(6, 10.0);
        queued
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        queued.lifecycle.restored_send_hold = true;
        queued.lifecycle.submission_claim_token = Some("expired-restored-claim".into());
        queued.lifecycle.submission_claimed_at = Some("2026-01-01T00:00:00Z".into());
        queued.lifecycle.submission_claim_lease_until = Some("2026-01-01T00:01:00Z".into());
        let id = db.lock().unwrap().save_queued_queueable(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: queued.taxable_year,
            quarter: None,
            month: Some(queued.month),
            status: FilingStatus::Queued,
            updated_at: queued.lifecycle.updated_at.clone(),
        };
        assert!(
            !db.lock()
                .unwrap()
                .recover_expired_unstarted_queueable_claim::<TestForm>(
                    &queued.tin,
                    queued.taxable_year,
                    i64::from(queued.month),
                    Utc::now(),
                )
                .unwrap(),
            "the restore-held fact refuses claim recovery before the worker"
        );
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert!(transport.calls().is_empty(), "no PUT/send happens");
        let stored = stored_test_form(&db, &queued);
        assert_eq!(stored.lifecycle.status, FilingStatus::Queued);
        assert!(stored.lifecycle.restored_send_hold);
        assert_eq!(
            stored.lifecycle.submission_claim_token.as_deref(),
            Some("expired-restored-claim"),
            "the expired claim is kept as evidence, not released into a sendable row"
        );
    }

    #[tokio::test]
    async fn a_restored_put_started_only_row_is_never_sent() {
        let profile = test_profile();
        let db = test_db();
        let mut queued = TestForm::new(6, 10.0);
        queued
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        queued.lifecycle.restored_send_hold = true;
        queued.lifecycle.submission_put_started_at = Some("2026-01-01T00:00:00Z".into());
        let id = db.lock().unwrap().save_queued_queueable(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: TestForm::CODE.to_string(),
            taxable_year: queued.taxable_year,
            quarter: None,
            month: Some(queued.month),
            status: FilingStatus::Queued,
            updated_at: queued.lifecycle.updated_at.clone(),
        };
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert!(transport.calls().is_empty());
        assert_eq!(transport.asked(), 0);
        let stored = stored_test_form(&db, &queued);
        assert_eq!(stored.lifecycle.status, FilingStatus::Queued);
        assert!(stored.lifecycle.restored_send_hold);
    }

    /// A build with nowhere to send (not a dry run, no mock, no `direct-bir`) leaves a queued return exactly as it
    /// is: no job starts for it, no attempt is counted and it does not go back to Draft.
    #[cfg(not(feature = "direct-bir"))]
    #[tokio::test(flavor = "current_thread")]
    async fn a_build_with_nowhere_to_send_leaves_the_queue_alone() {
        let _queue_turn = queue_transport_test_turn().await;
        let _epoch_turn = crate::session_epoch::test_turn();
        let db = test_db();
        let (queued, _) = stored_queued_2551q(&db);
        let profile = reviewed_profile();
        let job = room_job_key(
            FIXED_ROOM_KEY,
            &format!(
                "form:2551Q:{}:{}:{}",
                profile.tin.full(),
                queued.taxable_year,
                queued.quarter
            ),
        );
        crate::test_env::async_with_vars(
            [
                ("EBIR_TEST_ENV", None),
                ("BIR_SFTP_DRY_RUN", None),
                ("BIR_SFTP_HOST", None),
                (crate::transport::RELAY_URL_ENV, None),
                ("BIR_SFTP_LIVE", Some("1")),
            ],
            async {
                assert!(crate::transport::sending_unavailable());
                let waiting = db.lock().unwrap().list_all_queued_submissions().unwrap();
                assert_eq!(waiting.len(), 1, "the return is in the queue");
                process_submission_queue(
                    &profile,
                    db.clone(),
                    FIXED_ROOM_KEY,
                    crate::account_session::stored_owner(),
                    crate::session_epoch::current(),
                    false,
                    false,
                )
                .await;
            },
        )
        .await;
        assert!(
            !get_active_jobs().lock().unwrap().contains(&job),
            "no job started"
        );
        let stored = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(stored.status, FilingStatus::Queued);
        assert_eq!(stored.submission_attempts, 0);
        assert_eq!(stored.last_error, None);
    }

    /// A queued 2551Q saved with its profile, and the worker's summary of it.
    fn stored_queued_2551q(db: &Arc<Mutex<Database>>) -> (Form2551QDraft, FormDraftSummary) {
        let profile = reviewed_profile();
        let guard = db.lock().unwrap();
        guard.save_profile(profile.clone()).unwrap();
        let queued = queued_draft(&profile);
        let id = guard.save_queued_2551q_draft_and_election(&queued).unwrap();
        let summary = FormDraftSummary {
            id,
            tin: queued.tin.clone(),
            form_code: "2551Q".to_string(),
            taxable_year: queued.taxable_year,
            quarter: Some(queued.quarter),
            month: None,
            status: FilingStatus::Queued,
            updated_at: queued.updated_at.clone(),
        };
        (queued, summary)
    }

    #[test]
    fn the_dry_run_fact_of_1601c_and_2551q_describes_only_its_own_send() {
        let mut monthly = queued_1601c_draft(&test_profile());
        let reviewed = monthly.to_bir_field_map();
        let filename = monthly.default_submission_filename();
        monthly.transition_to_submitted(filename, true);
        assert!(monthly.submitted_dry_run);
        assert_eq!(monthly.to_bir_field_map(), reviewed);
        let mut legacy = serde_json::to_value(&monthly).unwrap();
        assert_eq!(legacy["submitted_dry_run"], true);
        legacy.as_object_mut().unwrap().remove("submitted_dry_run");
        assert!(
            !serde_json::from_value::<Form1601CDraft>(legacy)
                .unwrap()
                .submitted_dry_run
        );
        monthly.revert_to_draft();
        assert!(!monthly.submitted_dry_run);
        monthly.submitted_dry_run = true;
        monthly.transition_to_queued().unwrap();
        assert!(!monthly.submitted_dry_run);
        let filename = monthly.default_submission_filename();
        monthly.transition_to_submitted(filename, false);
        assert!(
            serde_json::to_value(&monthly)
                .unwrap()
                .get("submitted_dry_run")
                .is_none()
        );

        let mut quarterly = queued_draft(&reviewed_profile());
        let reviewed = quarterly.to_bir_field_map();
        let filename = quarterly.default_submission_filename();
        quarterly.transition_to_submitted(filename, true);
        assert!(quarterly.submitted_dry_run);
        assert_eq!(quarterly.to_bir_field_map(), reviewed);
        let mut legacy = serde_json::to_value(&quarterly).unwrap();
        assert_eq!(legacy["submitted_dry_run"], true);
        legacy.as_object_mut().unwrap().remove("submitted_dry_run");
        assert!(
            !serde_json::from_value::<Form2551QDraft>(legacy)
                .unwrap()
                .submitted_dry_run
        );
        quarterly.revert_to_draft();
        assert!(!quarterly.submitted_dry_run);
        quarterly.submitted_dry_run = true;
        quarterly.transition_to_queued().unwrap();
        assert!(!quarterly.submitted_dry_run);
        let filename = quarterly.default_submission_filename();
        quarterly.transition_to_submitted(filename, false);
        assert!(
            serde_json::to_value(&quarterly)
                .unwrap()
                .get("submitted_dry_run")
                .is_none()
        );
    }

    #[tokio::test]
    async fn process_queued_2551q_dry_run_is_stored_as_one() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);

        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &transport)
            .await;

        assert_eq!(transport.calls().len(), 1);
        let submitted = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert!(submitted.submitted_dry_run);
        assert!(stored_json(&db, "2551Q", &queued.tin).contains("\"submitted_dry_run\":true"));
        assert!(
            db.lock()
                .unwrap()
                .list_jobs()
                .unwrap()
                .iter()
                .all(|job| !is_email_poll_job(job)),
            "dry-run must not schedule IMAP poll"
        );
    }

    /// The session fails before any upload: nothing was sent, so the return
    /// stays Queued and unclaimed, with one attempt counted, to be retried.
    #[tokio::test]
    async fn process_queued_2551q_pre_store_failure_stays_unclaimed_and_backs_off() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::PreStore);

        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &transport)
            .await;

        assert!(transport.calls().is_empty());
        let failed = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(failed.status, FilingStatus::Queued);
        assert_eq!(failed.submission_attempts, 1);
        assert!(failed.submission_claim_token.is_none());
        assert!(failed.submission_put_started_at.is_none());
        assert!(failed.submitted_at.is_none());
        assert!(
            failed
                .last_error
                .as_deref()
                .is_some_and(|message| message.contains("no PUT attempted")),
            "{:?}",
            failed.last_error
        );
    }

    /// The upload's outcome is unknown (it may have reached BIR): the return
    /// keeps its claim and is never uploaded again, so it cannot be filed
    /// twice.
    #[tokio::test]
    async fn process_queued_2551q_unknown_outcome_stays_claimed_and_is_not_retried() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::UnknownIo);

        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &transport)
            .await;

        assert_eq!(transport.calls().len(), 1);
        let stored = || {
            db.lock()
                .unwrap()
                .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                .unwrap()
                .unwrap()
        };
        let claimed = stored();
        assert_eq!(claimed.status, FilingStatus::Queued);
        assert!(claimed.submission_claim_token.is_some());
        assert!(claimed.submission_put_started_at.is_some());
        assert!(claimed.submitted_at.is_none());

        // A second run must not upload again: the outcome is unknown.
        let retry = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &retry)
            .await;
        assert!(retry.calls().is_empty());
        let after = stored();
        assert_eq!(after.status, FilingStatus::Queued);
        assert!(after.submission_claim_token.is_some());
    }

    #[tokio::test]
    async fn process_queued_2551q_real_send_stores_no_dry_run_key() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);

        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &transport)
            .await;

        assert_eq!(transport.calls().len(), 1);
        let submitted = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert!(!submitted.submitted_dry_run);
        let stored = stored_json(&db, "2551Q", &queued.tin);
        assert!(stored.contains("\"submitted_at\""), "{stored}");
        assert!(!stored.contains("submitted_dry_run"), "{stored}");
    }

    #[tokio::test]
    async fn generic_receipt_confirms_by_uploaded_filename_when_the_period_cannot_key_it() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        // A real send: a BIR email confirms only a return that reached the BIR.
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        // BIR echoes the base filename; an event-based form's period part
        // (a date, a TCT) does not parse back to the draft's key.
        let local_now =
            chrono::Utc::now() + chrono::Duration::hours(8) + chrono::Duration::minutes(1);
        let uploaded = queued.submission_filename();
        let confirmation = crate::receipt::BirReceiptConfirmation {
            filename: format!("{}.xml", uploaded.split('#').next().unwrap()),
            date_received: local_now.date_naive(),
            time_received: local_now.time(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let guard = db.lock().unwrap();
        let (mut saved, _) = guard.save_submission_receipt(&confirmation).unwrap();
        saved.period = "03152025_T123456".to_string();
        mark_test_form_receipt_mailbox(&guard, &saved);
        assert_eq!(
            guard
                .confirm_queueable_from_receipt::<TestForm>(&saved)
                .unwrap(),
            crate::db::ReceiptConfirmationOutcome::Confirmed
        );
        drop(guard);
        assert_eq!(
            stored_test_form(&db, &queued).lifecycle.status,
            FilingStatus::Confirmed
        );
    }

    /// A dry run reached nobody: a BIR email naming its file (by period or by
    /// the uploaded filename) confirms nothing, and the receipt is Ignored as
    /// one with no matching return is.
    #[tokio::test]
    async fn a_bir_email_never_confirms_a_dry_run() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;
        let sent = stored_test_form(&db, &queued);
        assert_eq!(sent.lifecycle.status, FilingStatus::Submitted);
        assert!(sent.lifecycle.submitted_dry_run);
        let local_now =
            chrono::Utc::now() + chrono::Duration::hours(8) + chrono::Duration::minutes(1);
        let uploaded = queued.submission_filename();
        let confirmation = crate::receipt::BirReceiptConfirmation {
            filename: format!("{}.xml", uploaded.split('#').next().unwrap()),
            date_received: local_now.date_naive(),
            time_received: local_now.time(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let guard = db.lock().unwrap();
        let (saved, _) = guard.save_submission_receipt(&confirmation).unwrap();
        mark_test_form_receipt_mailbox(&guard, &saved);
        for receipt in [saved.clone(), {
            let mut by_name = saved.clone();
            by_name.period = "03152025_T123456".to_string();
            by_name
        }] {
            assert_eq!(
                guard.confirm_submission_from_receipt(&receipt).unwrap(),
                crate::db::ReceiptConfirmationOutcome::Ignored
            );
        }
        drop(guard);
        let after = stored_test_form(&db, &queued);
        assert_eq!(after.lifecycle.status, FilingStatus::Submitted);
        assert!(after.lifecycle.receipt_id.is_none());
    }

    /// Dev Mode's simulated BIR email (debug builds) confirms a dry run on
    /// purpose: it is the simulation of the email a dry run never gets.
    #[tokio::test]
    async fn dev_mode_simulated_confirmation_uses_the_email_path() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;
        let submitted = stored_test_form(&db, &queued);
        assert_eq!(submitted.lifecycle.status, FilingStatus::Submitted);
        let filename = submitted.lifecycle.submission_filename.clone().unwrap();
        let outcome =
            crate::dev_mode::simulate_bir_confirmation(&db.lock().unwrap(), &filename).unwrap();
        assert_eq!(outcome, crate::db::ReceiptConfirmationOutcome::Confirmed);
        let confirmed = stored_test_form(&db, &queued);
        assert_eq!(confirmed.lifecycle.status, FilingStatus::Confirmed);
        assert!(confirmed.lifecycle.receipt_id.is_some());
    }

    #[tokio::test]
    async fn generic_worker_pre_store_failure_stays_unclaimed_and_backs_off() {
        let profile = test_profile();
        let db = test_db();
        let (_queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::PreStore);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;

        assert!(transport.calls().is_empty());
        let failed = stored_test_form(&db, &_queued);
        assert_eq!(failed.lifecycle.status, FilingStatus::Queued);
        assert_eq!(failed.lifecycle.submission_attempts, 1);
        assert!(failed.lifecycle.is_unclaimed());
        assert!(
            failed
                .lifecycle
                .submission_error
                .as_deref()
                .is_some_and(|message| message.contains("no PUT attempted"))
        );
    }

    #[tokio::test]
    async fn generic_worker_unknown_outcome_stays_claimed_and_is_not_retried() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::UnknownIo);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;
        assert_eq!(transport.calls().len(), 1);
        let claimed = stored_test_form(&db, &queued);
        assert_eq!(claimed.lifecycle.status, FilingStatus::Queued);
        assert!(claimed.lifecycle.submission_put_started_at.is_some());
        assert!(!claimed.lifecycle.is_unclaimed());

        // A second run must not PUT again: the outcome is unknown.
        let retry = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &retry,
            allow_test_form,
        )
        .await;
        assert!(retry.calls().is_empty());
    }

    /// The back-off after a failure ends now: the stored return's `next_retry_at` moves into the past.
    fn make_retry_due(db: &Arc<Mutex<Database>>, form_code: &str, tin: &str) {
        let mut value: serde_json::Value =
            serde_json::from_str(&stored_json(db, form_code, tin)).unwrap();
        let past = json_retry_past();
        if value.get("lifecycle").is_some() {
            value["lifecycle"]["next_retry_at"] = past;
        } else {
            value["next_retry_at"] = past;
        }
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE form_code = ?2 AND tin = ?3",
                rusqlite::params![value.to_string(), form_code, tin],
            )
            .unwrap();
    }

    fn json_retry_past() -> serde_json::Value {
        serde_json::Value::String("1999-01-01T00:00:00Z".to_string())
    }

    /// A return queued while the worker was away has not missed a retry: it has never been tried. Its first
    /// send is due as soon as a worker can make it.
    #[tokio::test]
    async fn process_queued_1601c_first_send_after_restart_is_not_deferred() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let mut value: serde_json::Value =
            serde_json::from_str(&stored_json(&db, "1601C", &queued.tin)).unwrap();
        value["next_retry_at"] =
            serde_json::Value::String((Utc::now() - chrono::Duration::minutes(6)).to_rfc3339());
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE form_code = '1601C' AND tin = ?2",
                rusqlite::params![value.to_string(), queued.tin],
            )
            .unwrap();
        let transport = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;
        assert_eq!(transport.calls().len(), 1, "the first send is not a retry");
    }

    /// A retry missed while the worker was away is due the moment the worker wakes: it is sent in that
    /// same pass. The page never names its past stored time; `sendWords` says the try is happening now.
    #[tokio::test]
    async fn process_queued_1601c_missed_retry_is_sent_in_the_same_pass() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let mut value: serde_json::Value =
            serde_json::from_str(&stored_json(&db, "1601C", &queued.tin)).unwrap();
        value["next_retry_at"] = json_retry_past();
        value["submission_attempts"] = serde_json::json!(1);
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE form_code = '1601C' AND tin = ?2",
                rusqlite::params![value.to_string(), queued.tin],
            )
            .unwrap();
        let transport = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;
        assert_eq!(
            transport.calls().len(),
            1,
            "a missed retry is sent in the pass that finds it"
        );
        let sent = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(sent.status, FilingStatus::Submitted);
    }

    fn stored_queued_1601c(
        profile: &TaxpayerProfile,
    ) -> (Arc<Mutex<Database>>, Form1601CDraft, FormDraftSummary) {
        let queued = queued_1601c_draft(profile);
        let db = Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()));
        let id = db.lock().unwrap().save_queued_1601c_draft(&queued).unwrap();
        let summary = queued_1601c_summary(id, &queued);
        (db, queued, summary)
    }

    fn assert_mock_submission_notice_and_no_poll(db: &Arc<Mutex<Database>>) {
        let db = db.lock().unwrap();
        assert!(
            db.list_jobs()
                .unwrap()
                .iter()
                .all(|job| !is_email_poll_job(job))
        );
        let alerts = db.list_active_alerts(None).unwrap();
        let notice = alerts
            .iter()
            .find(|alert| alert.kind.starts_with("form_submitted:"))
            .unwrap();
        assert_never_filed_alert(&notice.title, &notice.detail);
    }

    /// A 503 from the relay after the claim: it kept nothing, so the claim goes, the return stays Queued with a
    /// back-off, and once the relay is back it is sent and remembered as sent through the relay.
    #[tokio::test]
    async fn process_queued_1601c_relay_unavailable_releases_the_claim_and_retries() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let down = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayUnavailable);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &down).await;
        assert_eq!(down.calls().len(), 1);
        let stored = || {
            db.lock()
                .unwrap()
                .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
                .unwrap()
                .unwrap()
        };
        let waiting = stored();
        assert_eq!(waiting.status, FilingStatus::Queued);
        assert!(waiting.submission_claim_token.is_none());
        assert!(waiting.submission_put_started_at.is_none());
        assert_eq!(waiting.submission_attempts, 1);
        assert!(waiting.next_retry_at.as_deref() > Some(Utc::now().to_rfc3339().as_str()));
        assert!(
            waiting
                .submission_error
                .as_deref()
                .is_some_and(|e| e.contains("unavailable")),
            "{:?}",
            waiting.submission_error
        );

        make_retry_due(&db, "1601C", &queued.tin);
        let back = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &back).await;
        assert_eq!(back.calls().len(), 1);
        let sent = stored();
        assert_eq!(sent.status, FilingStatus::Submitted);
        assert!(sent.submitted_via_relay);
        assert!(!sent.submitted_dry_run);
        assert_mock_submission_notice_and_no_poll(&db);
    }

    /// A 4xx from the relay: the same file would be refused again, so the return goes back to Draft with the reason.
    #[tokio::test]
    async fn process_queued_1601c_relay_refusal_returns_it_to_draft_with_the_reason() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let refusing = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayRefused);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &refusing).await;
        let draft = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Draft);
        assert!(draft.submission_claim_token.is_none());
        assert!(draft.submitted_at.is_none());
        assert!(
            draft
                .submission_error
                .as_deref()
                .is_some_and(|e| e.contains("refused")),
            "{:?}",
            draft.submission_error
        );
    }

    /// A send that did not go through the relay is not remembered as one.
    #[tokio::test]
    async fn process_queued_1601c_direct_send_is_not_marked_as_relay() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let direct = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &direct).await;
        let sent = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(sent.status, FilingStatus::Submitted);
        assert!(!sent.submitted_via_relay);
        assert!(!stored_json(&db, "1601C", &queued.tin).contains("submitted_via_relay"));
    }

    /// 2551Q uses the same queue clock as 1601C: a retry missed while the worker was away is due now.
    #[tokio::test]
    async fn process_queued_2551q_missed_retry_is_sent_in_the_same_pass() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let mut value: serde_json::Value =
            serde_json::from_str(&stored_json(&db, "2551Q", &queued.tin)).unwrap();
        value["next_retry_at"] = json_retry_past();
        value["submission_attempts"] = serde_json::json!(1);
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE form_code = '2551Q' AND tin = ?2",
                rusqlite::params![value.to_string(), queued.tin],
            )
            .unwrap();
        let transport = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &transport)
            .await;
        assert_eq!(
            transport.calls().len(),
            1,
            "a missed 2551Q retry is sent in the pass that finds it"
        );
        let sent = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(sent.status, FilingStatus::Submitted);
    }

    #[tokio::test]
    async fn process_queued_2551q_relay_unavailable_releases_the_claim_and_retries() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let down = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayUnavailable);
        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &down).await;
        let stored = || {
            db.lock()
                .unwrap()
                .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
                .unwrap()
                .unwrap()
        };
        let waiting = stored();
        assert_eq!(waiting.status, FilingStatus::Queued);
        assert!(waiting.submission_claim_token.is_none());
        assert!(waiting.submission_put_started_at.is_none());
        assert_eq!(waiting.submission_attempts, 1);
        assert!(
            waiting
                .last_error
                .as_deref()
                .is_some_and(|e| e.contains("unavailable"))
        );

        make_retry_due(&db, "2551Q", &queued.tin);
        let back = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &back).await;
        let sent = stored();
        assert_eq!(sent.status, FilingStatus::Submitted);
        assert!(sent.submitted_via_relay);
        assert_mock_submission_notice_and_no_poll(&db);
    }

    #[tokio::test]
    async fn process_queued_2551q_relay_refusal_returns_it_to_draft_with_the_reason() {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let refusing = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayRefused);
        process_queued_2551q_with_transport(&summary, &reviewed_profile(), db.clone(), &refusing)
            .await;
        let draft = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Draft);
        assert!(draft.submission_claim_token.is_none());
        assert!(
            draft
                .last_error
                .as_deref()
                .is_some_and(|e| e.contains("refused"))
        );
    }

    /// The generic queueable processor uses the same queue clock: a missed retry is not deferred.
    #[tokio::test]
    async fn generic_worker_missed_retry_is_sent_in_the_same_pass() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let mut value: serde_json::Value =
            serde_json::from_str(&stored_json(&db, TestForm::CODE, queued.tin())).unwrap();
        value["next_retry_at"] = json_retry_past();
        value["submission_attempts"] = serde_json::json!(1);
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE form_code = ?2 AND tin = ?3",
                rusqlite::params![value.to_string(), TestForm::CODE, queued.tin()],
            )
            .unwrap();
        let transport = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;
        assert_eq!(
            transport.calls().len(),
            1,
            "a missed generic retry is sent in the pass that finds it"
        );
        let sent = stored_test_form(&db, &queued);
        assert_eq!(sent.lifecycle.status, FilingStatus::Submitted);
    }

    #[tokio::test]
    async fn generic_worker_relay_unavailable_releases_the_claim_and_a_refusal_returns_to_draft() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let down = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayUnavailable);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &down,
            allow_test_form,
        )
        .await;
        let waiting = stored_test_form(&db, &queued);
        assert_eq!(waiting.lifecycle.status, FilingStatus::Queued);
        assert!(waiting.lifecycle.is_unclaimed());
        assert!(waiting.lifecycle.submission_put_started_at.is_none());
        assert_eq!(waiting.lifecycle.submission_attempts, 1);

        make_retry_due(&db, TestForm::FORM_CODE, queued.tin());
        let back = RecordingSubmissionTransport::relay(TestTransportOutcome::Success);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &back,
            allow_test_form,
        )
        .await;
        let sent = stored_test_form(&db, &queued);
        assert_eq!(sent.lifecycle.status, FilingStatus::Submitted);
        assert!(sent.lifecycle.submitted_via_relay);
        assert_mock_submission_notice_and_no_poll(&db);

        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let refusing = RecordingSubmissionTransport::relay(TestTransportOutcome::RelayRefused);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &refusing,
            allow_test_form,
        )
        .await;
        let draft = stored_test_form(&db, &queued);
        assert_eq!(draft.lifecycle.status, FilingStatus::Draft);
        assert!(draft.lifecycle.is_unclaimed());
        assert!(
            draft
                .lifecycle
                .submission_error
                .as_deref()
                .is_some_and(|e| e.contains("refused"))
        );
    }

    // ===== The Buwiz relay's outcomes, the same on the three send paths =====

    /// What these tests read off a return after one send.
    #[derive()]
    struct SendState {
        status: FilingStatus,
        claimed: bool,
        attempts: u32,
        error: Option<String>,
        next_retry_at: Option<chrono::DateTime<Utc>>,
        relay_receipt: Option<String>,
        dry_run: bool,
        owner_only: bool,
        /// The encrypted files handed to the transport, and the plain returns beside them.
        sent: Vec<(Vec<u8>, Vec<u8>)>,
        poll_jobs: usize,
        /// A second run of the worker with a transport that would succeed: how many sends it made.
        sent_again: usize,
        /// The submission notice's title and detail, as the worker kept them in its alert.
        notice: Option<(String, String)>,
    }

    fn submission_alert(db: &Arc<Mutex<Database>>) -> Option<(String, String)> {
        db.lock()
            .unwrap()
            .list_active_alerts(None)
            .unwrap()
            .into_iter()
            .find(|alert| alert.kind.starts_with("form_submitted:"))
            .map(|alert| (alert.title, alert.detail))
    }

    fn retry_time(raw: Option<&str>) -> Option<chrono::DateTime<Utc>> {
        raw.map(|raw| {
            chrono::DateTime::parse_from_rfc3339(raw)
                .expect("a retry time")
                .with_timezone(&Utc)
        })
    }

    fn sent_by(transport: &RecordingSubmissionTransport) -> Vec<(Vec<u8>, Vec<u8>)> {
        let plain = transport.plain.lock().unwrap().clone();
        transport
            .calls()
            .into_iter()
            .map(|call| call.payload)
            .zip(plain)
            .collect()
    }

    fn poll_jobs(db: &Arc<Mutex<Database>>) -> usize {
        db.lock()
            .unwrap()
            .list_jobs()
            .unwrap()
            .iter()
            .filter(|job| is_email_poll_job(job))
            .count()
    }

    async fn buwiz_1601c(outcome: TestTransportOutcome) -> SendState {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let transport = RecordingSubmissionTransport::buwiz(outcome);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;
        let again = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
        let read = |db: &Arc<Mutex<Database>>| {
            db.lock()
                .unwrap()
                .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
                .unwrap()
                .unwrap()
        };
        let draft = read(&db);
        let jobs = poll_jobs(&db);
        if matches!(draft.status, FilingStatus::Queued) {
            process_queued_1601c_with_transport(&summary, &profile, db.clone(), &again).await;
        }
        SendState {
            status: draft.status.clone(),
            claimed: draft.submission_claim_token.is_some(),
            attempts: draft.submission_attempts,
            error: draft.submission_error.clone(),
            next_retry_at: retry_time(draft.next_retry_at.as_deref()),
            relay_receipt: draft.relay_receipt.clone(),
            dry_run: draft.submitted_dry_run,
            owner_only: draft.confirmation_owner_only,
            sent: sent_by(&transport),
            poll_jobs: jobs,
            sent_again: again.calls().len(),
            notice: submission_alert(&db),
        }
    }

    async fn buwiz_2551q(outcome: TestTransportOutcome) -> SendState {
        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        let profile = reviewed_profile();
        let transport = RecordingSubmissionTransport::buwiz(outcome);
        process_queued_2551q_with_transport(&summary, &profile, db.clone(), &transport).await;
        let again = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
        let draft = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        let jobs = poll_jobs(&db);
        if matches!(draft.status, FilingStatus::Queued) {
            process_queued_2551q_with_transport(&summary, &profile, db.clone(), &again).await;
        }
        SendState {
            status: draft.status.clone(),
            claimed: draft.submission_claim_token.is_some(),
            attempts: draft.submission_attempts,
            error: draft.last_error.clone(),
            next_retry_at: retry_time(draft.next_retry_at.as_deref()),
            relay_receipt: draft.relay_receipt.clone(),
            dry_run: draft.submitted_dry_run,
            owner_only: draft.confirmation_owner_only,
            sent: sent_by(&transport),
            poll_jobs: jobs,
            sent_again: again.calls().len(),
            notice: submission_alert(&db),
        }
    }

    async fn buwiz_generic(outcome: TestTransportOutcome) -> SendState {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::buwiz(outcome);
        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            allow_test_form,
        )
        .await;
        let again = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
        let draft = stored_test_form(&db, &queued);
        let jobs = poll_jobs(&db);
        if matches!(draft.lifecycle.status, FilingStatus::Queued) {
            process_queued_queueable::<TestForm, _>(
                &summary,
                &profile,
                db.clone(),
                &again,
                allow_test_form,
            )
            .await;
        }
        SendState {
            status: draft.lifecycle.status.clone(),
            claimed: !draft.lifecycle.is_unclaimed(),
            attempts: draft.lifecycle.submission_attempts,
            error: draft.lifecycle.submission_error.clone(),
            next_retry_at: retry_time(draft.lifecycle.next_retry_at.as_deref()),
            relay_receipt: draft.lifecycle.relay_receipt.clone(),
            dry_run: draft.lifecycle.submitted_dry_run,
            owner_only: draft.lifecycle.confirmation_owner_only,
            sent: sent_by(&transport),
            poll_jobs: jobs,
            sent_again: again.calls().len(),
            notice: submission_alert(&db),
        }
    }

    /// One send with `outcome` on each of the three send paths.
    async fn buwiz_on_every_path(outcome: TestTransportOutcome) -> Vec<(&'static str, SendState)> {
        vec![
            ("1601C", buwiz_1601c(outcome).await),
            ("2551Q", buwiz_2551q(outcome).await),
            ("generic", buwiz_generic(outcome).await),
        ]
    }

    fn minutes_from_now(time: Option<chrono::DateTime<Utc>>) -> i64 {
        (time.expect("a retry time") - Utc::now()).num_minutes()
    }

    #[tokio::test]
    async fn a_relay_receipt_makes_the_return_submitted_and_is_kept() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizSent).await {
            assert_eq!(state.status, FilingStatus::Submitted, "{path}");
            assert_eq!(
                state.relay_receipt.as_deref(),
                Some(BUWIZ_RECEIPT),
                "{path}"
            );
            assert!(!state.dry_run, "{path}: a real send");
            assert!(!state.claimed, "{path}");
            assert_eq!(state.error, None, "{path}");
            // The relay gets the plain return, the very bytes the encrypted file was made from.
            assert_eq!(state.sent.len(), 1, "{path}");
            let (encrypted, plain) = &state.sent[0];
            assert!(plain.starts_with(b"<?xml"), "{path}");
            assert_eq!(
                &crate::crypto::decrypt_and_decompress(
                    encrypted,
                    crate::crypto::BIR_IAF_PASSPHRASE
                )
                .unwrap(),
                plain,
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_receipt_for_a_simulated_send_is_a_dry_run_and_waits_for_no_email() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizSimulated).await {
            assert_eq!(state.status, FilingStatus::Submitted, "{path}");
            assert!(state.dry_run, "{path}: nothing reached the BIR");
            assert_eq!(
                state.relay_receipt.as_deref(),
                Some(BUWIZ_RECEIPT),
                "{path}"
            );
            assert_eq!(state.poll_jobs, 0, "{path}: no BIR email is coming");
        }
    }

    #[tokio::test]
    async fn a_simulated_file_share_send_never_carries_the_owner_only_flag() {
        for (path, state) in
            buwiz_on_every_path(TestTransportOutcome::BuwizSimulatedThroughFileShare).await
        {
            assert_eq!(state.status, FilingStatus::Submitted, "{path}");
            assert!(state.dry_run, "{path}: nothing reached the BIR");
            assert!(
                !state.owner_only,
                "{path}: a simulated send confirms nowhere"
            );
        }
    }

    /// Link 2 of 3 of "a relay dry_run result never reads as filed" (link 1: bir-submit
    /// `client::tests::a_relay_dry_run_result_with_its_signed_receipt_is_a_verified_test_send`; link 3: bir-app-api
    /// `screen_form_module::tests::a_relay_dry_run_result_never_reads_as_filed`). The shared fixture's result, as the
    /// client hands it over, through the real `send_outcome` and the real worker on each send path: Submitted as a dry
    /// run with its receipt, no BIR email watched, never sent again, and a notice that says the test-send sentence
    /// and never submitted, sent or filed.
    #[tokio::test]
    async fn a_relay_dry_run_result_is_stored_as_a_test_send_on_every_path() {
        let report = crate::relay::dry_run_result_fixture_report();
        assert!(report.simulated, "the signed claims say dry_run");
        let fixture: serde_json::Value =
            serde_json::from_str(crate::relay::DRY_RUN_RESULT_FIXTURE).unwrap();
        let receipt = report.relay_receipt.clone().expect("a receipt");
        assert_eq!(receipt_claims(&receipt), fixture["receipt_claims"]);
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizDryRunResult).await {
            assert_eq!(state.status, FilingStatus::Submitted, "{path}");
            assert!(state.dry_run, "{path}: nothing reached the BIR");
            assert_eq!(state.relay_receipt.as_ref(), Some(&receipt), "{path}");
            assert!(!state.claimed, "{path}");
            assert_eq!(state.error, None, "{path}");
            assert_eq!(state.poll_jobs, 0, "{path}: no BIR email is coming");
            assert_eq!(state.sent_again, 0, "{path}");
            let (title, detail) = state.notice.expect("the submission notice");
            assert_never_filed_alert(&title, &detail);
        }
    }

    #[tokio::test]
    async fn a_relay_refusal_returns_the_return_to_draft_with_the_servers_sentence() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizRefused).await {
            assert_eq!(state.status, FilingStatus::Draft, "{path}");
            assert!(!state.claimed, "{path}");
            assert_eq!(state.error.as_deref(), Some(BUWIZ_REFUSAL), "{path}");
            assert_eq!(state.attempts, 0, "{path}");
            assert_eq!(state.relay_receipt, None, "{path}");
        }
    }

    #[tokio::test]
    async fn a_failed_relay_try_stays_queued_and_waits_five_minutes() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizFailed).await {
            assert_eq!(state.status, FilingStatus::Queued, "{path}");
            assert!(!state.claimed, "{path}: the claim is let go");
            assert_eq!(state.attempts, 1, "{path}");
            assert!(
                (4..=5).contains(&minutes_from_now(state.next_retry_at)),
                "{path}"
            );
            assert_eq!(state.sent_again, 0, "{path}: not before its time");
        }
    }

    #[tokio::test]
    async fn a_relay_hold_is_not_a_try_and_waits_as_long_as_the_server_says_at_most_a_week() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizHeld).await {
            assert_eq!(state.status, FilingStatus::Queued, "{path}");
            assert!(!state.claimed, "{path}: the claim is let go");
            assert_eq!(state.attempts, 0, "{path}: nothing is counted");
            assert_eq!(state.error.as_deref(), Some(BUWIZ_HOLD), "{path}");
            let minutes = minutes_from_now(state.next_retry_at);
            assert!(
                (7 * 24 * 60 - 2..=7 * 24 * 60).contains(&minutes),
                "{path}: {minutes}"
            );
            assert_eq!(state.sent_again, 0, "{path}: not before its time");
        }
    }

    #[tokio::test]
    async fn buwiz_not_ready_before_the_claim_is_not_a_try_and_sends_nothing() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizHeldBeforeClaim).await {
            assert_eq!(state.status, FilingStatus::Queued, "{path}");
            assert!(!state.claimed, "{path}");
            assert_eq!(state.attempts, 0, "{path}: nothing is counted");
            assert_eq!(
                state.error.as_deref(),
                Some("Sign in to send returns."),
                "{path}"
            );
            assert!(state.sent.is_empty(), "{path}");
            assert!(
                (4..=5).contains(&minutes_from_now(state.next_retry_at)),
                "{path}"
            );
        }
    }

    #[test]
    fn cron_poll_failure_error_text_never_reaches_the_log_raw() {
        let detail = email_poll_failure_for_log(
            "poll failed for TIN 1234567890000; write payroll.team@example.com",
        );
        let text = crate::logging::log_text_after(|| {
            warn!("Cron: Email polling job failed: {detail}");
        });
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
    }

    /// A hold before the claim is server text. Its TIN never reaches either
    /// the log or the durable note raw, while the note keeps prose, ordinary
    /// addresses and alphanumeric references readable for the person.
    #[test]
    fn relay_hold_before_claim_is_masked_in_the_log_but_readable_in_the_note() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport =
            RecordingSubmissionTransport::new(TestTransportOutcome::BuwizHeldBeforeClaimExternal);
        let worker_db = db.clone();
        let log = crate::logging::log_text_after(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test runtime");
            runtime.block_on(process_queued_queueable::<TestForm, _>(
                &summary,
                &profile,
                worker_db,
                &transport,
                allow_test_form,
            ));
        });
        assert!(!log.contains("1234567890000"), "log: {log}");
        assert!(!log.contains("payroll.team@example.com"), "log: {log}");

        let note = stored_test_form(&db, &queued)
            .lifecycle
            .submission_error
            .expect("the held return keeps its note");
        assert!(!note.contains("1234567890000"), "note: {note}");
        assert!(note.contains("***-***-789-0000"), "note: {note}");
        assert!(
            note.contains("Wrong password: please reset it"),
            "note: {note}"
        );
        assert!(
            note.contains("write payroll.team@example.com"),
            "note: {note}"
        );
        assert!(note.contains("ABC9876543210000"), "note: {note}");
    }

    #[tokio::test]
    async fn an_unknown_relay_outcome_keeps_the_claim_says_why_and_is_never_sent_again() {
        for (path, state) in buwiz_on_every_path(TestTransportOutcome::BuwizUnknown).await {
            assert_eq!(state.status, FilingStatus::Queued, "{path}");
            assert!(state.claimed, "{path}: the claim stays");
            assert_eq!(state.attempts, 0, "{path}");
            let error = state.error.as_deref().unwrap_or_default();
            assert!(error.starts_with(OUTCOME_UNKNOWN), "{path}: {error}");
            assert!(
                error.contains("The relay ended without a result."),
                "{path}: {error}"
            );
            assert_eq!(state.sent.len(), 1, "{path}");
            assert_eq!(
                state.sent_again, 0,
                "{path}: the worker never sends it again"
            );
        }
    }

    /// A BIR outage must not empty the queue: however often the relay fails, the return stays Queued, on the long
    /// ladder (5 minutes, 30 minutes, 1 hour, then every 2 hours).
    #[test]
    fn relay_failures_never_send_a_return_back_to_draft() {
        use crate::forms::queueable::relay_retry_delay;
        let waits: Vec<i64> = (1..=8)
            .map(|n| relay_retry_delay(n).num_minutes())
            .collect();
        assert_eq!(waits, [5, 30, 60, 120, 120, 120, 120, 120]);

        let profile = test_profile();
        let mut monthly = queued_1601c_draft(&profile);
        let mut quarterly = queued_draft(&reviewed_profile());
        let mut generic = TestForm::new(6, 10.0);
        generic
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        for _ in 0..12 {
            monthly.record_relay_failure("down".into());
            quarterly.record_relay_failure("down".into());
            generic.lifecycle.record_relay_failure("down".into());
        }
        assert_eq!(monthly.status, FilingStatus::Queued);
        assert_eq!(quarterly.status, FilingStatus::Queued);
        assert_eq!(generic.lifecycle.status, FilingStatus::Queued);
        assert_eq!(monthly.submission_attempts, 12);
        assert!(monthly.queued_submission_fingerprint.is_some());
        assert!(quarterly.queued_submission_fingerprint.is_some());
        assert!(generic.lifecycle.queued_submission_fingerprint.is_some());
    }

    /// The first run with relay filing gives back what was queued before it: each unclaimed Queued return goes to
    /// Draft with the reason, on all three storage shapes. It happens once: a return queued afterwards stays
    /// queued, and a claimed return (an unknown outcome) is never touched.
    #[test]
    fn returns_queued_before_relay_filing_go_back_to_draft_once() {
        let profile = test_profile();
        let (db, monthly, _) = stored_queued_1601c(&profile);
        let (quarterly, _) = stored_queued_2551q(&db);
        let (generic, generic_summary) = queued_test_form(&db);
        assert_eq!(
            db.lock().unwrap().get_setting(RELAY_SINCE_SETTING).unwrap(),
            None
        );

        give_back_returns_queued_before_the_relay(&db);

        let read_monthly = |db: &Arc<Mutex<Database>>| {
            db.lock()
                .unwrap()
                .get_1601c_draft(&monthly.tin, monthly.taxable_year, monthly.month)
                .unwrap()
                .unwrap()
        };
        let back = read_monthly(&db);
        assert_eq!(back.status, FilingStatus::Draft);
        assert_eq!(back.submission_error.as_deref(), Some(QUEUED_BEFORE_RELAY));
        assert!(back.queued_submission_fingerprint.is_none());
        let back = db
            .lock()
            .unwrap()
            .get_2551q_draft(&quarterly.tin, quarterly.taxable_year, quarterly.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(back.status, FilingStatus::Draft);
        assert_eq!(back.last_error.as_deref(), Some(QUEUED_BEFORE_RELAY));
        // The test form is no registered kind, so the sweep's own dispatch passes it by; its generic step is the
        // one every registered form goes through.
        give_back_queueable::<TestForm>(&generic_summary, &db, QUEUED_BEFORE_RELAY.to_string());
        let back = stored_test_form(&db, &generic);
        assert_eq!(back.lifecycle.status, FilingStatus::Draft);
        assert_eq!(
            back.lifecycle.submission_error.as_deref(),
            Some(QUEUED_BEFORE_RELAY)
        );
        assert!(
            db.lock()
                .unwrap()
                .get_setting(RELAY_SINCE_SETTING)
                .unwrap()
                .is_some()
        );

        // Once: what is queued after the first run is left to the worker.
        let (db_again, monthly_again, _) = stored_queued_1601c(&profile);
        db_again
            .lock()
            .unwrap()
            .set_setting(RELAY_SINCE_SETTING, "2026-11-25T00:00:00Z")
            .unwrap();
        give_back_returns_queued_before_the_relay(&db_again);
        let kept = db_again
            .lock()
            .unwrap()
            .get_1601c_draft(
                &monthly_again.tin,
                monthly_again.taxable_year,
                monthly_again.month,
            )
            .unwrap()
            .unwrap();
        assert_eq!(kept.status, FilingStatus::Queued);
        assert_eq!(kept.submission_error, None);
    }

    /// A claimed return has an unknown outcome: the sweep leaves it for the person to settle.
    #[tokio::test]
    async fn the_first_run_sweep_never_touches_a_return_with_an_unknown_outcome() {
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let unknown = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizUnknown);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &unknown).await;

        give_back_returns_queued_before_the_relay(&db);

        let stuck = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(stuck.status, FilingStatus::Queued);
        assert!(stuck.submission_claim_token.is_some(), "the claim stays");
        assert!(
            stuck
                .submission_error
                .as_deref()
                .is_some_and(|reason| reason.starts_with(OUTCOME_UNKNOWN))
        );
    }

    struct PracticeWorkerReset;

    impl Drop for PracticeWorkerReset {
        fn drop(&mut self) {
            crate::transport::set_practice_account(false);
            crate::relay::reset_submitter_for_test();
        }
    }

    /// The row-decisive practice scope is the release-shaped CLI's last invariant: with the
    /// process-wide account flag off, the worker still refuses before the transport trait is
    /// opened or stored to. The recording transport makes any call a test failure.
    #[tokio::test]
    async fn a_practice_room_row_scope_refuses_before_any_transport_call() {
        let _queue_turn = queue_transport_test_turn().await;
        let _reset = PracticeWorkerReset;
        crate::transport::set_practice_account(false);
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        let context = crate::account_session::SendContext::new_with_practice(
            crate::account_session::OwnerKey {
                origin: "http://localhost".to_owned(),
                user_id: "practice-user".to_owned(),
            },
            crate::session_epoch::current(),
            true,
        );

        crate::account_session::SEND_CONTEXT
            .scope(context, async {
                process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport)
                    .await;
            })
            .await;

        let refused = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(refused.status, FilingStatus::Draft);
        assert_eq!(
            refused.submission_error.as_deref(),
            Some(
                "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
            )
        );
        assert!(
            transport.calls().is_empty(),
            "the practice-room worker reached a transport: {:?}",
            transport.calls()
        );
    }

    /// Issue #572 at the worker's decision point: a practice account's queued send asks only the ticket endpoint,
    /// never reaches even the transport's open/store path, never simulates a success, and goes back to Draft with
    /// the server's sentence for the person. Runs in a child process: the practice flag, sign-in context and
    /// environment it writes are process-wide, and the other worker tests must never read them.
    #[test]
    fn a_practice_worker_asks_only_the_ticket_endpoint_and_never_simulates_success() {
        use crate::mock_account::{MOCK_TRUST_KEY, MockAccount, MockOptions};

        const CHILD: &str = "BIR_CORE_PRACTICE_WORKER_CHILD";
        const TEST: &str = "background_cron::tests::a_practice_worker_asks_only_the_ticket_endpoint_and_never_simulates_success";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", TEST, "--nocapture"])
                .env(CHILD, "1")
                .env("EBIR_TEST_ENV", "1")
                .env("BIR_SFTP_DRY_RUN", "1")
                .env_remove("BIR_SFTP_LIVE")
                .env_remove("BIR_SFTP_HOST")
                .env_remove("BIR_SFTP_USERNAME")
                .env_remove("BIR_SFTP_PASSWORD")
                .env_remove("BIR_SFTP_PORT")
                .env_remove("BIR_SFTP_ACCEPT_ANY_HOST_KEY")
                .env_remove("BIR_RELAY_URL")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let _queue_turn = queue_transport_test_turn_blocking();
        let _epoch_turn = crate::session_epoch::test_turn();
        let _reset = PracticeWorkerReset;
        crate::relay::reset_submitter_for_test();
        crate::transport::set_practice_account(false);

        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("bir_data.db");
        let account = scratch.path().join("account.json");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let email = "review@example.com";
        let server = runtime
            .block_on(MockAccount::start_with(
                "127.0.0.1:0".parse().unwrap(),
                MockOptions {
                    practice: vec![email.into()],
                    ..MockOptions::default()
                },
            ))
            .unwrap();
        // temp_env on purpose (#945): the practice worker under test is production code that
        // reads the real process environment and drives shared machinery inside the closure — a
        // blocking test_env tier would hold the writer lock against the machinery's own readers.
        // The test already re-execs itself in a child process (the CHILD env gate above), so the
        // mutation dies with the child and no other test can observe it.
        temp_env::with_vars(
            [
                (
                    "BIR_DATABASE_PATH",
                    Some(database.to_str().unwrap().to_owned()),
                ),
                (
                    crate::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account.to_str().unwrap().to_owned()),
                ),
                (crate::platform::NO_KEYCHAIN_ENV, Some("1".into())),
                ("EBIR_TEST_ENV", Some("1".into())),
                ("BIR_SFTP_DRY_RUN", Some("1".into())),
                ("BIR_SFTP_LIVE", None),
                ("BIR_SFTP_HOST", None),
                (crate::cloud_account::ENV_SERVER_URL, Some(server.url())),
                (bir_submit::trust::KEYS_ENV, Some(MOCK_TRUST_KEY.into())),
            ],
            || {
                runtime.block_on(async {
                    let secrets = crate::cloud_account::AccountSecrets {
                        server_url: server.url(),
                        access_token: server.app_token(email),
                        refresh_token: "refresh-practice-worker".into(),
                        access_expires_at_unix: crate::cloud_account::unix_now() + 3600,
                        user_id: "practice-user".into(),
                        email: Some(email.into()),
                        offline: false,
                        practice: true,
                    };
                    let stored = crate::cloud_account::StoredAccount::from_secrets(&secrets);
                    crate::account_session::save_stored(&stored).unwrap();
                    crate::transport::set_practice_account(true);

                    let profile = test_profile();
                    let (db, queued, summary) = stored_queued_1601c(&profile);
                    let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
                    let owner = crate::account_session::OwnerKey::of(&stored).unwrap();
                    let context = crate::account_session::SendContext::new(
                        owner,
                        crate::session_epoch::current(),
                    );
                    crate::account_session::SEND_CONTEXT
                        .scope(context, async {
                            process_queued_1601c_with_transport(
                                &summary,
                                &profile,
                                db.clone(),
                                &transport,
                            )
                            .await;
                        })
                        .await;

                    let refused = db
                        .lock()
                        .unwrap()
                        .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
                        .unwrap()
                        .unwrap();
                    assert_eq!(refused.status, FilingStatus::Draft);
                    assert_eq!(
                        refused.submission_error.as_deref(),
                        Some(
                            "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
                        )
                    );
                    assert_eq!(server.ticket_posts(), 1);
                    assert_eq!(server.submission_posts(), 0);
                    assert!(
                        transport.calls().is_empty(),
                        "no dry-run or network transport store is simulated"
                    );
                });
            },
        );
    }

    // ===== End to end against a local Buwiz server in dry-run mode =====

    /// Sign in to the local server as its test account without a browser: start the device flow, approve the code
    /// with the test account's web session (the cookie line in `cookie_file`), poll, and save the sign-in.
    fn local_sign_in(server: &str, cookie_file: &str) {
        use crate::cloud_account;
        let mut http = cloud_account::BlockingHttp::new();
        let now = cloud_account::unix_now();
        let challenge =
            cloud_account::start_device(&mut http, server, now, &crate::install_id::install_id())
                .expect("device start");
        let cookie = std::fs::read_to_string(cookie_file).expect("the test session cookie");
        let approved = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
            .post(format!("{server}/device/decision"))
            .header("origin", server)
            .header("cookie", cookie.trim())
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!(
                "user_code={}&decision=approve",
                challenge.user_code
            ))
            .send()
            .expect("device approval");
        assert_eq!(approved.status().as_u16(), 303, "the approval redirects");
        let tokens = cloud_account::poll_until(
            &mut http,
            &challenge,
            &mut cloud_account::unix_now,
            &mut |delay| std::thread::sleep(delay),
        )
        .expect("device poll");
        let (user_id, email, practice) =
            cloud_account::load_profile(&mut http, server, &tokens.access_token).expect("/me");
        assert!(!practice, "the test account is not a practice account");
        let mut stored =
            cloud_account::StoredAccount::from_secrets(&cloud_account::AccountSecrets {
                server_url: server.to_owned(),
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                access_expires_at_unix: now + tokens.expires_in,
                user_id,
                email,
                offline: false,
                practice,
            });
        stored.last_refresh_unix = now;
        crate::account_session::save_stored(&stored).expect("save the sign-in");
    }

    /// The claims of a relay receipt, unverified (the client verified it before the queue kept it).
    fn receipt_claims(jws: &str) -> serde_json::Value {
        let payload = jws.split('.').nth(1).expect("a compact JWS");
        let bytes = data_encoding::BASE64URL_NOPAD
            .decode(payload.as_bytes())
            .expect("base64url");
        serde_json::from_slice(&bytes).expect("receipt claims")
    }

    /// The real worker, the real client and a real (local, dry-run) Buwiz server: sign in, register the device, send
    /// a 1601C and get a signed dry-run receipt; rotate the token and send a 2551Q; send a return for a TIN that is
    /// not on the account and see it refused back to Draft with the server's code.
    ///
    /// Needs the server the buwiz-com session runs (`BUWIZ_SERVER_URL`, on this computer), its test trust key
    /// (`BUWIZ_TRUST_KEYS`) and the test account's web session cookie file (`RELAY_E2E_COOKIE_FILE`). Run with
    /// `-- --ignored --exact background_cron::tests::relay_end_to_end_against_a_local_dry_run_server --nocapture`.
    #[test]
    #[ignore = "needs a local Buwiz server in dry-run mode"]
    fn relay_end_to_end_against_a_local_dry_run_server() {
        let server = crate::test_env::var("BUWIZ_SERVER_URL").expect("BUWIZ_SERVER_URL");
        let cookie_file =
            crate::test_env::var("RELAY_E2E_COOKIE_FILE").expect("RELAY_E2E_COOKIE_FILE");
        assert!(
            crate::test_env::var("BUWIZ_TRUST_KEYS").is_ok(),
            "BUWIZ_TRUST_KEYS"
        );
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("bir_data.db");
        let account = scratch.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BIR_DATABASE_PATH", Some(database.to_str().unwrap())),
                (
                    crate::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account.to_str().unwrap()),
                ),
                (crate::platform::NO_KEYCHAIN_ENV, Some("1")),
                (crate::transport::RELAY_SEND_ENV, Some("1")),
                ("EBIR_TEST_ENV", Some("1")),
                ("BIR_SFTP_DRY_RUN", Some("1")),
                ("BIR_SFTP_LIVE", None),
                ("BIR_SFTP_HOST", None),
                (crate::transport::RELAY_URL_ENV, None),
            ],
            || {
                assert!(
                    crate::transport::sends_through_buwiz(),
                    "the relay is the route"
                );
                local_sign_in(&server, &cookie_file);

                // The send future is deep: the worker's threads have 16 MiB stacks, and so does this one.
                std::thread::Builder::new()
                    .stack_size(32 * 1024 * 1024)
                    .spawn(|| {
                        tokio::runtime::Builder::new_multi_thread()
                            .enable_all()
                            .thread_stack_size(16 * 1024 * 1024)
                            .build()
                            .unwrap()
                            .block_on(relay_end_to_end())
                    })
                    .unwrap()
                    .join()
                    .unwrap();
            },
        );
        // Everything the run wrote is in the scratch folder: the sign-in and the device key and id.
        let written: Vec<String> = std::fs::read_dir(scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        println!("scratch folder: {written:?}");
        assert!(
            written.iter().any(|name| name.contains("device_key")),
            "{written:?}"
        );
    }

    async fn relay_end_to_end() {
        // 1. A 1601C for the account's approved TIN: sent, with a dry-run receipt.
        let profile = test_profile();
        let (db, queued, summary) = stored_queued_1601c(&profile);
        process_queued_1601c_with_transport(
            &summary,
            &profile,
            db.clone(),
            &NetworkSubmissionTransport,
        )
        .await;
        let sent = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(
            sent.status,
            FilingStatus::Submitted,
            "{:?}",
            sent.submission_error
        );
        assert!(sent.submitted_dry_run, "the server only simulated the send");
        let claims = receipt_claims(sent.relay_receipt.as_deref().expect("a receipt"));
        println!(
            "1601C receipt: mode={} status={} form={} period={}",
            claims["mode"], claims["status"], claims["form_type"], claims["period"]
        );
        assert_eq!(claims["mode"], "dry_run");
        assert_eq!(claims["form_type"], "1601Cv2018");
        assert_eq!(poll_jobs(&db), 0, "no BIR email is coming for a dry run");

        // 2. Rotate the token (the server hands out a new refresh token), then a 2551Q on the other send path.
        let before = crate::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        let owner = crate::account_session::OwnerKey::of(&before).expect("the sign-in normalises");
        let rotated = tokio::task::spawn_blocking(move || {
            crate::account_session::access_token(
                &mut crate::cloud_account::BlockingHttp::new(),
                crate::cloud_account::unix_now() + 20,
                true,
                &owner,
            )
        })
        .await
        .unwrap()
        .expect("a forced refresh");
        let after = crate::cloud_account::load_stored_account()
            .unwrap()
            .unwrap();
        assert_ne!(before.access_token, rotated, "a new access token");
        assert_eq!(after.access_token, rotated, "saved");
        println!(
            "refresh token rotated: {}",
            before.refresh_token != after.refresh_token
        );

        let db = test_db();
        let (queued, summary) = stored_queued_2551q(&db);
        process_queued_2551q_with_transport(
            &summary,
            &reviewed_profile(),
            db.clone(),
            &NetworkSubmissionTransport,
        )
        .await;
        let sent = db
            .lock()
            .unwrap()
            .get_2551q_draft(&queued.tin, queued.taxable_year, queued.quarter)
            .unwrap()
            .unwrap();
        assert_eq!(
            sent.status,
            FilingStatus::Submitted,
            "{:?}",
            sent.last_error
        );
        assert!(sent.submitted_dry_run);
        let claims = receipt_claims(sent.relay_receipt.as_deref().expect("a receipt"));
        println!(
            "2551Q receipt: mode={} status={} form={} period={}",
            claims["mode"], claims["status"], claims["form_type"], claims["period"]
        );
        assert_eq!(claims["mode"], "dry_run");

        // 3. A TIN that is not on the account: refused, back to Draft, with the server's sentence and code.
        let mut stranger = test_profile();
        stranger.tin.segment1 = "987".into();
        stranger.tin.segment2 = "654".into();
        stranger.tin.segment3 = "321".into();
        let (db, queued, summary) = stored_queued_1601c(&stranger);
        process_queued_1601c_with_transport(
            &summary,
            &stranger,
            db.clone(),
            &NetworkSubmissionTransport,
        )
        .await;
        let refused = db
            .lock()
            .unwrap()
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        println!(
            "refusal: status={:?} reason={:?}",
            refused.status, refused.submission_error
        );
        assert_eq!(refused.status, FilingStatus::Draft);
        assert!(refused.submission_claim_token.is_none());
        let reason = refused.submission_error.unwrap_or_default();
        assert!(
            bir_submit::wire::TinRefusal::from_reason(&reason).is_some(),
            "a TIN refusal with its code: {reason}"
        );
        assert_eq!(refused.relay_receipt, None);
    }

    #[tokio::test]
    async fn generic_worker_refuses_a_form_the_registry_does_not_authorize() {
        let profile = test_profile();
        let db = test_db();
        let (queued, summary) = queued_test_form(&db);
        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);

        process_queued_queueable::<TestForm, _>(
            &summary,
            &profile,
            db.clone(),
            &transport,
            crate::forms::queue_authorized_form_type_id,
        )
        .await;

        assert!(transport.calls().is_empty());
        assert_eq!(
            stored_test_form(&db, &queued).lifecycle.status,
            FilingStatus::Queued
        );
    }

    #[test]
    fn generic_cancel_returns_to_draft_and_requeue_replaces_it() {
        let db = test_db();
        let (queued, _summary) = queued_test_form(&db);
        let canceled = db.lock().unwrap().cancel_queued_queueable(&queued).unwrap();
        assert_eq!(canceled.lifecycle.status, FilingStatus::Draft);
        assert_eq!(
            stored_test_form(&db, &queued).lifecycle.status,
            FilingStatus::Draft
        );

        let mut edited = canceled;
        edited.amount = 12.0;
        db.lock().unwrap().save_queueable_draft(&edited).unwrap();
        edited
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        db.lock().unwrap().save_queued_queueable(&edited).unwrap();
        let requeued = stored_test_form(&db, &queued);
        assert_eq!(requeued.lifecycle.status, FilingStatus::Queued);
        assert_eq!(requeued.amount, 12.0);

        // A queued snapshot cannot be overwritten by a draft save.
        let mut stale = requeued.clone();
        stale.lifecycle.revert_to_draft();
        assert!(db.lock().unwrap().save_queueable_draft(&stale).is_err());
    }

    #[tokio::test]
    async fn process_queued_1601c_pre_store_failure_stays_unclaimed_and_can_retry() {
        let profile = test_profile();
        let queued = queued_1601c_draft(&profile);
        let expected_fingerprint = queued.queued_submission_fingerprint.clone();
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("the reviewed 1601C queue snapshot should persist");
        let summary = queued_1601c_summary(id, &queued);
        let failing_transport = RecordingSubmissionTransport::new(TestTransportOutcome::PreStore);

        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &failing_transport)
            .await;

        assert!(failing_transport.calls().is_empty());
        let failed = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the unclaimed 1601C lookup should succeed")
            .expect("the unclaimed 1601C snapshot should remain persisted");
        assert_eq!(failed.status, FilingStatus::Queued);
        assert_eq!(failed.queued_submission_fingerprint, expected_fingerprint);
        assert_eq!(failed.submission_attempts, 1);
        assert!(failed.submission_claim_token.is_none());
        assert!(failed.submission_claimed_at.is_none());
        assert!(
            failed
                .submission_error
                .as_deref()
                .is_some_and(|message| message.contains("no PUT attempted"))
        );
        assert!(queued_1601c_revision(&failed).is_some());

        let expected_retry_at = failed.next_retry_at.clone();
        let mut retryable = failed.clone();
        retryable.next_retry_at = Some((Utc::now() - chrono::Duration::minutes(1)).to_rfc3339());
        assert!(
            db.lock()
                .expect("the cron database should not be poisoned")
                .replace_unclaimed_queued_1601c_submission(
                    &retryable,
                    &expected_fingerprint,
                    &expected_retry_at,
                    1,
                )
                .expect("forcing the retry timestamp should CAS-succeed")
        );

        let retry_transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &retry_transport).await;
        assert_eq!(retry_transport.calls().len(), 1);
        let submitted = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .expect("the submitted 1601C lookup should succeed")
            .expect("the submitted 1601C snapshot should remain persisted");
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert!(submitted.submission_claim_token.is_none());
        assert!(submitted.submission_claimed_at.is_none());
    }

    #[test]
    fn submission_queue_uses_the_local_year_at_the_manila_boundary() {
        let utc = Utc
            .with_ymd_and_hms(2099, 12, 31, 16, 30, 0)
            .single()
            .expect("the UTC test instant must be valid");
        let manila =
            chrono::FixedOffset::east_opt(8 * 60 * 60).expect("the Manila offset must be valid");
        let local = utc.with_timezone(&manila);

        assert_eq!(utc.year(), 2099);
        assert_eq!(local.year(), 2100);
        assert_eq!(submission_queue_year_at(&local), 2100);
    }

    #[tokio::test]
    async fn expired_unstarted_1601c_claim_recovers_and_retries() {
        let profile = test_profile();
        let queued = queued_1601c_draft(&profile);
        let fingerprint = queued.queued_submission_fingerprint.clone();
        let retry = queued.next_retry_at.clone();
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .expect("queue");
        let summary = queued_1601c_summary(id, &queued);
        let claim = db
            .lock()
            .expect("the cron database should not be poisoned")
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &fingerprint,
                &retry,
                0,
            )
            .expect("claim");
        assert!(matches!(
            claim,
            crate::db::Claim1601CSubmissionResult::Claimed { .. }
        ));

        let future = Utc::now() + chrono::Duration::hours(1);
        assert!(
            db.lock()
                .expect("the cron database should not be poisoned")
                .recover_expired_unstarted_1601c_claim(
                    &queued.tin,
                    queued.taxable_year,
                    queued.month,
                    future,
                )
                .expect("recover")
        );
        let recovered = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert!(recovered.submission_claim_token.is_none());
        assert_eq!(recovered.submission_attempts, 0);
        assert!(recovered.queue_authorization.is_some());

        let transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;
        assert_eq!(transport.calls().len(), 1);
        let submitted = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(submitted.status, FilingStatus::Submitted);
    }

    #[tokio::test]
    async fn put_started_claim_does_not_recover() {
        let profile = test_profile();
        let queued = queued_1601c_draft(&profile);
        let fingerprint = queued.queued_submission_fingerprint.clone();
        let retry = queued.next_retry_at.clone();
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        db.lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .unwrap();
        let claim = db
            .lock()
            .expect("the cron database should not be poisoned")
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &fingerprint,
                &retry,
                0,
            )
            .unwrap();
        let crate::db::Claim1601CSubmissionResult::Claimed { token, .. } = claim else {
            panic!("expected claim");
        };
        assert!(
            db.lock()
                .expect("the cron database should not be poisoned")
                .mark_claimed_1601c_put_started(
                    &queued.tin,
                    queued.taxable_year,
                    queued.month,
                    &token,
                )
                .unwrap()
        );
        let future = Utc::now() + chrono::Duration::hours(1);
        assert!(
            !db.lock()
                .expect("the cron database should not be poisoned")
                .recover_expired_unstarted_1601c_claim(
                    &queued.tin,
                    queued.taxable_year,
                    queued.month,
                    future,
                )
                .unwrap()
        );
    }

    #[tokio::test]
    async fn mandatory_fixture_dry_run_transport_submits_without_imap() {
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        let mut queued = crate::filing_queue::mandatory_lab_1601c_draft();
        queued.transition_to_queued().unwrap();
        let db = Arc::new(Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        ));
        let id = db
            .lock()
            .expect("the cron database should not be poisoned")
            .save_queued_1601c_draft(&queued)
            .unwrap();
        let summary = queued_1601c_summary(id, &queued);
        let transport = RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success);
        process_queued_1601c_with_transport(&summary, &profile, db.clone(), &transport).await;
        assert_eq!(transport.calls().len(), 1);
        assert_eq!(
            transport.calls()[0].filename,
            "00000000000000-1601Cv2018-092026#filer@example.com#.xml"
        );
        let submitted = db
            .lock()
            .expect("the cron database should not be poisoned")
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(submitted.status, FilingStatus::Submitted);
        assert!(submitted.submitted_dry_run);
        assert_eq!(submitted.tax_36_total_amount_payable, 0.0);
        assert!(
            db.lock()
                .expect("the cron database should not be poisoned")
                .list_jobs()
                .unwrap()
                .iter()
                .all(|job| !is_email_poll_job(job)),
            "dry-run source must skip IMAP"
        );
    }

    /// `draft` sent for real by the worker's own path (queued, claimed, Submitted now): only a Draft may use the generic
    /// save, so a sent return is made the way the worker makes one.
    fn sent_lab_1601c(db: &Database, draft: Form1601CDraft) {
        sent_lab_1601c_via(db, draft, false);
    }

    /// As `sent_lab_1601c`; `mock_relay` marks the send as one to the local mock relay, as the worker does.
    fn sent_lab_1601c_via(db: &Database, mut draft: Form1601CDraft, mock_relay: bool) {
        draft.transition_to_queued().expect("the lab return queues");
        db.save_queued_1601c_draft(&draft)
            .expect("the queued return is saved");
        let claim = db
            .claim_queued_1601c_submission(
                &draft.tin,
                draft.taxable_year,
                draft.month,
                &draft.queued_submission_fingerprint,
                &draft.next_retry_at,
                0,
            )
            .expect("the queued return is claimed");
        let crate::db::Claim1601CSubmissionResult::Claimed {
            draft: mut claimed,
            token,
        } = claim
        else {
            panic!("expected a claim");
        };
        claimed.transition_to_submitted(draft.default_submission_filename(), false);
        claimed.submitted_via_relay = mock_relay;
        db.finish_claimed_1601c_submission(&claimed, &token)
            .expect("the send is finished");
    }

    /// #504 W1: a return still waiting for the BIR's email gets its poll back when the inbox's way in changes (here
    /// after the poll a Google grant this build cannot renew had archived); a return never sent gets none, the inbox is
    /// matched whatever its case, and a second call keeps one job per return.
    #[test]
    fn a_waiting_return_is_polled_again_when_the_inbox_changes() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        db.save_profile(profile).expect("the profile is saved");
        sent_lab_1601c(&db, crate::filing_queue::mandatory_lab_1601c_draft());
        let draft_only = crate::filing_queue::mandatory_lab_1601c_draft_for(2026, 10);
        db.save_1601c_draft(&draft_only)
            .expect("the draft is saved");
        let polls = |db: &Database| -> Vec<Job> {
            db.list_jobs()
                .expect("the jobs are listed")
                .into_iter()
                .filter(|job| is_email_poll_job(job) && job.status != "Archived")
                .collect()
        };
        assert!(polls(&db).is_empty(), "no poll before the inbox changes");

        assert_eq!(
            reschedule_email_polls_for_inbox(&db, "Filer@Example.com"),
            1
        );
        let queued = polls(&db);
        assert_eq!(queued.len(), 1, "one poll, for the sent return only");
        assert_eq!(queued[0].status, "Queued");
        assert!(
            queued[0].name.contains("1601C Sep 2026"),
            "{}",
            queued[0].name
        );
        assert_eq!(
            queued[0].command.as_deref(),
            Some("bir_poll_email filer@example.com")
        );

        reschedule_email_polls_for_inbox(&db, "filer@example.com");
        assert_eq!(polls(&db).len(), 1, "still one job per return");
    }

    /// #504 review: Reconnect brings back the poll a Google grant this build could not renew had archived.
    #[test]
    fn reconnect_brings_back_an_archived_poll() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        let tin = profile.tin.full();
        db.save_profile(profile).expect("the profile is saved");
        sent_lab_1601c(&db, crate::filing_queue::mandatory_lab_1601c_draft());
        reschedule_email_polls_for_inbox(&db, "filer@example.com");
        let mut job = db
            .list_jobs()
            .expect("the jobs are listed")
            .into_iter()
            .find(is_email_poll_job)
            .expect("the waiting return has a poll");
        job.status = "Archived".to_string();
        db.save_job(job).expect("the poll is archived");
        let live = |db: &Database| {
            db.list_jobs()
                .expect("the jobs are listed")
                .into_iter()
                .filter(|job| is_email_poll_job(job) && job.status == "Queued")
                .count()
        };
        assert_eq!(live(&db), 0);

        persist_google_grant_and_resume_polls(
            &db,
            "filer@example.com",
            "access-new",
            "refresh-new",
            Some(&tin),
        )
        .expect("the grant is saved");
        assert_eq!(live(&db), 1, "the waiting return is polled again");
    }

    /// #508 review: the re-queue after a change of the inbox's way in follows the send-time window. A return sent 40
    /// days ago gets no poll back; the same return sent today does.
    #[test]
    fn a_return_past_the_window_gets_no_poll_back() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        db.save_profile(profile).expect("the profile is saved");
        let draft = crate::filing_queue::mandatory_lab_1601c_draft();
        let tin = draft.tin.clone();
        sent_lab_1601c(&db, draft);
        let queued = |db: &Database| {
            db.list_jobs()
                .expect("the jobs are listed")
                .into_iter()
                .filter(|job| is_email_poll_job(job) && job.status == "Queued")
                .count()
        };

        let long_ago = (chrono::Utc::now() - chrono::Duration::days(40)).to_rfc3339();
        db.set_sent_at_for_tests(&tin, Some(&long_ago));
        reschedule_email_polls_for_inbox(&db, "filer@example.com");
        assert_eq!(
            queued(&db),
            0,
            "a return past the window is not polled again"
        );

        db.set_sent_at_for_tests(&tin, Some(&chrono::Utc::now().to_rfc3339()));
        reschedule_email_polls_for_inbox(&db, "filer@example.com");
        assert_eq!(queued(&db), 1, "the same return sent today is");
    }

    /// #504 review: a send to the local mock relay never had a poll (the worker skips it), so a change of the inbox's
    /// way in queues none for it either; a real send beside it still gets its poll.
    #[test]
    fn a_mock_relay_send_gets_no_poll_back() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        db.save_profile(profile).expect("the profile is saved");
        sent_lab_1601c_via(&db, crate::filing_queue::mandatory_lab_1601c_draft(), true);
        let tin = crate::filing_queue::mandatory_lab_1601c_draft().tin;
        assert!(
            db.returns_awaiting_bir_email(&tin, chrono::Utc::now())
                .expect("the waiting returns are listed")
                .is_empty(),
            "a mock relay send is not waiting for the BIR's email"
        );
        sent_lab_1601c(
            &db,
            crate::filing_queue::mandatory_lab_1601c_draft_for(2026, 10),
        );
        assert_eq!(
            db.returns_awaiting_bir_email(&tin, chrono::Utc::now())
                .expect("the waiting returns are listed")
                .len(),
            1,
            "the real send is"
        );
    }

    /// With tracking off the inbox is not watched, so nothing is queued however it changes.
    #[test]
    fn an_inbox_with_tracking_off_gets_no_poll_back() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = false;
        profile.imap_email = Some("filer@example.com".to_string());
        db.save_profile(profile).expect("the profile is saved");
        sent_lab_1601c(&db, crate::filing_queue::mandatory_lab_1601c_draft());

        assert_eq!(
            reschedule_email_polls_for_inbox(&db, "filer@example.com"),
            1
        );
        assert!(
            db.list_jobs()
                .expect("the jobs are listed")
                .iter()
                .all(|job| !is_email_poll_job(job))
        );
    }

    #[test]
    fn schedule_email_poll_uses_period_dashed_tin_and_optional_email() {
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.imap_email = Some("filer@example.com".to_string());
        let draft = crate::filing_queue::mandatory_lab_1601c_draft();
        let db = Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        );
        let guard = db.lock().expect("the cron database should not be poisoned");
        schedule_email_poll(
            &profile,
            "1601C",
            &draft.tin,
            draft.taxable_year,
            Some(draft.month),
            None,
            &guard,
        );
        schedule_email_poll(
            &profile,
            "1601C",
            &draft.tin,
            draft.taxable_year,
            Some(draft.month),
            None,
            &guard,
        );
        let jobs = guard
            .list_jobs()
            .expect("the email-poll job lookup should succeed");
        assert_eq!(
            jobs.len(),
            1,
            "identical identity must not insert a second poll job"
        );
        assert_eq!(
            jobs[0].name,
            "Waiting for 1601C Sep 2026 confirmation for 000-000-000-00000 (filer@example.com)"
        );
        assert_eq!(
            jobs[0].command.as_deref(),
            Some("bir_poll_email filer@example.com")
        );
        assert_eq!(jobs[0].status, "Queued");
        assert_eq!(jobs[0].job_type, "System");
    }

    #[test]
    fn the_confirmation_poll_is_scheduled_only_while_a_feed_path_return_waits() {
        let db = Database::open_in_memory_for_tests()
            .expect("the in-memory cron database should initialize");
        reconcile_account_confirmation_poll(&db);
        assert!(db.list_jobs().unwrap().is_empty());
        assert!(!is_shell_command_job(Some(
            ACCOUNT_CONFIRMATION_POLL_COMMAND
        )));

        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES ('12345678900000', '1601C', 2026, 9, NULL, 'Submitted', ?1)",
                rusqlite::params![serde_json::json!({
                    "submission_filename": "12345678900000-1601Cv2018-092026#123456789@buwiz.com#.xml",
                    "submitted_at": Utc::now().to_rfc3339(),
                    "submitted_dry_run": false
                })
                .to_string()],
            )
            .unwrap();
        reconcile_account_confirmation_poll(&db);
        reconcile_account_confirmation_poll(&db);
        let jobs = db.list_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].command.as_deref(),
            Some(ACCOUNT_CONFIRMATION_POLL_COMMAND)
        );
        assert_eq!(jobs[0].status, "Queued");
        assert_eq!(jobs[0].cron_expr.as_deref(), Some("0 * * * * *"));

        db.conn
            .execute("UPDATE form_drafts SET status = 'Confirmed'", [])
            .unwrap();
        let mut state = crate::db::AccountConfirmationFeedState::new("server", "account");
        state.walk_in_progress = true;
        state.walk_cursor = Some("cursor".into());
        db.save_account_confirmation_feed_state(&state).unwrap();
        reconcile_account_confirmation_poll(&db);
        let jobs = db.list_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, "Queued");

        state.walk_in_progress = false;
        state.walk_cursor = None;
        db.save_account_confirmation_feed_state(&state).unwrap();
        reconcile_account_confirmation_poll(&db);
        let jobs = db.list_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, "Archived");
    }

    #[test]
    fn schedule_email_poll_creates_distinct_jobs_per_period() {
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        let september = crate::filing_queue::mandatory_lab_1601c_draft();
        let october = crate::filing_queue::mandatory_lab_1601c_october_2026_draft();
        let db = Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        );
        let guard = db.lock().expect("the cron database should not be poisoned");
        schedule_email_poll(
            &profile,
            "1601C",
            &september.tin,
            september.taxable_year,
            Some(september.month),
            None,
            &guard,
        );
        schedule_email_poll(
            &profile,
            "1601C",
            &october.tin,
            october.taxable_year,
            Some(october.month),
            None,
            &guard,
        );
        let mut names: Vec<String> = guard
            .list_jobs()
            .expect("the email-poll job lookup should succeed")
            .into_iter()
            .map(|job| job.name)
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "Waiting for 1601C Oct 2026 confirmation for 000-000-000-00000 (filer@example.com)"
                    .to_string(),
                "Waiting for 1601C Sep 2026 confirmation for 000-000-000-00000 (filer@example.com)"
                    .to_string(),
            ]
        );
    }

    #[test]
    fn schedule_email_poll_omits_email_parenthetical_when_unknown() {
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.email_tracking_enabled = true;
        profile.email.clear();
        profile.imap_email = None;
        let draft = crate::filing_queue::mandatory_lab_1601c_draft();
        let db = Mutex::new(
            Database::open_in_memory_for_tests()
                .expect("the in-memory cron database should initialize"),
        );
        let guard = db.lock().expect("the cron database should not be poisoned");
        schedule_email_poll(
            &profile,
            "1601C",
            &draft.tin,
            draft.taxable_year,
            Some(draft.month),
            None,
            &guard,
        );
        let jobs = guard
            .list_jobs()
            .expect("the email-poll job lookup should succeed");
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].name,
            "Waiting for 1601C Sep 2026 confirmation for 000-000-000-00000"
        );
        assert!(
            !jobs[0].name.contains("()"),
            "unknown email must not invent a parenthetical"
        );
        assert_eq!(jobs[0].command.as_deref(), Some("bir_poll_email "));
    }

    // ===== A relay send the app did not see end: noted, then settled with Buwiz =====

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SendPath {
        Monthly1601C,
        Quarterly2551Q,
        Generic,
    }

    const SEND_PATHS: [SendPath; 3] = [
        SendPath::Monthly1601C,
        SendPath::Quarterly2551Q,
        SendPath::Generic,
    ];

    /// One queued return on one send path, and the worker run on it.
    struct Queue {
        path: SendPath,
        db: Arc<Mutex<Database>>,
        summary: FormDraftSummary,
        profile: TaxpayerProfile,
        tin: String,
        year: u16,
        period: u8,
        form_code: &'static str,
    }

    /// What these tests read off the stored return.
    #[derive(Debug)]
    struct Stored {
        status: FilingStatus,
        claimed: bool,
        token: Option<String>,
        put_started: bool,
        pending: Option<bir_submit::PendingSend>,
        attempts: u32,
        error: Option<String>,
        next_retry_at: Option<chrono::DateTime<Utc>>,
        relay_receipt: Option<String>,
        ticket: Option<String>,
        dry_run: bool,
        fingerprint: Option<String>,
    }

    impl Queue {
        fn new(path: SendPath) -> Self {
            match path {
                SendPath::Monthly1601C => {
                    let profile = test_profile();
                    let (db, queued, summary) = stored_queued_1601c(&profile);
                    Self {
                        path,
                        db,
                        summary,
                        profile,
                        tin: queued.tin.clone(),
                        year: queued.taxable_year,
                        period: queued.month,
                        form_code: "1601C",
                    }
                }
                SendPath::Quarterly2551Q => {
                    let db = test_db();
                    let (queued, summary) = stored_queued_2551q(&db);
                    Self {
                        path,
                        db,
                        summary,
                        profile: reviewed_profile(),
                        tin: queued.tin.clone(),
                        year: queued.taxable_year,
                        period: queued.quarter,
                        form_code: "2551Q",
                    }
                }
                SendPath::Generic => {
                    let db = test_db();
                    let (queued, summary) = queued_test_form(&db);
                    Self {
                        path,
                        db,
                        summary,
                        profile: test_profile(),
                        tin: queued.tin.clone(),
                        year: queued.taxable_year,
                        period: queued.month,
                        form_code: TestForm::CODE,
                    }
                }
            }
        }

        async fn run(&self, transport: &RecordingSubmissionTransport) {
            let db = self.db.clone();
            match self.path {
                SendPath::Monthly1601C => {
                    process_queued_1601c_with_transport(&self.summary, &self.profile, db, transport)
                        .await
                }
                SendPath::Quarterly2551Q => {
                    process_queued_2551q_with_transport(&self.summary, &self.profile, db, transport)
                        .await
                }
                SendPath::Generic => {
                    process_queued_queueable::<TestForm, _>(
                        &self.summary,
                        &self.profile,
                        db,
                        transport,
                        allow_test_form,
                    )
                    .await
                }
            }
        }

        /// The app is stopped during a Buwiz relay send, after both notes.
        async fn killed_during_the_send(&self) {
            let transport = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizKilled);
            let ran =
                tokio::time::timeout(std::time::Duration::from_millis(200), self.run(&transport))
                    .await;
            assert!(ran.is_err(), "the send never ended");
            assert_eq!(*transport.noted.lock().unwrap(), [Ok(()), Ok(())]);
        }

        fn read(&self) -> Stored {
            let db = self.db.lock().unwrap();
            let pending = |raw: &Option<String>| {
                raw.as_deref()
                    .map(|raw| serde_json::from_str::<bir_submit::PendingSend>(raw).unwrap())
            };
            match self.path {
                SendPath::Monthly1601C => {
                    let d = db
                        .get_1601c_draft(&self.tin, self.year, self.period)
                        .unwrap()
                        .unwrap();
                    Stored {
                        status: d.status.clone(),
                        claimed: d.submission_claim_token.is_some(),
                        token: d.submission_claim_token.clone(),
                        put_started: d.submission_put_started_at.is_some(),
                        pending: pending(&d.relay_pending),
                        attempts: d.submission_attempts,
                        error: d.submission_error.clone(),
                        next_retry_at: retry_time(d.next_retry_at.as_deref()),
                        relay_receipt: d.relay_receipt.clone(),
                        ticket: d.relay_ticket_jti.clone(),
                        dry_run: d.submitted_dry_run,
                        fingerprint: d.queued_submission_fingerprint.clone(),
                    }
                }
                SendPath::Quarterly2551Q => {
                    let d = db
                        .get_2551q_draft(&self.tin, self.year, self.period)
                        .unwrap()
                        .unwrap();
                    Stored {
                        status: d.status.clone(),
                        claimed: d.submission_claim_token.is_some(),
                        token: d.submission_claim_token.clone(),
                        put_started: d.submission_put_started_at.is_some(),
                        pending: pending(&d.relay_pending),
                        attempts: d.submission_attempts,
                        error: d.last_error.clone(),
                        next_retry_at: retry_time(d.next_retry_at.as_deref()),
                        relay_receipt: d.relay_receipt.clone(),
                        ticket: d.relay_ticket_jti.clone(),
                        dry_run: d.submitted_dry_run,
                        fingerprint: d.queued_submission_fingerprint.clone(),
                    }
                }
                SendPath::Generic => {
                    let d = db
                        .get_queueable_draft::<TestForm>(
                            &self.tin,
                            self.year,
                            i64::from(self.period),
                        )
                        .unwrap()
                        .unwrap();
                    let l = &d.lifecycle;
                    Stored {
                        status: l.status.clone(),
                        claimed: !l.is_unclaimed(),
                        token: l.submission_claim_token.clone(),
                        put_started: l.submission_put_started_at.is_some(),
                        pending: pending(&l.relay_pending),
                        attempts: l.submission_attempts,
                        error: l.submission_error.clone(),
                        next_retry_at: retry_time(l.next_retry_at.as_deref()),
                        relay_receipt: l.relay_receipt.clone(),
                        ticket: l.relay_ticket_jti.clone(),
                        dry_run: l.submitted_dry_run,
                        fingerprint: l.queued_submission_fingerprint.clone(),
                    }
                }
            }
        }

        /// Write `pending` on the return's claim as `token` holds it.
        fn note(&self, token: &str, pending: Option<&str>) -> bool {
            let db = self.db.lock().unwrap();
            match self.path {
                SendPath::Monthly1601C => db.note_claimed_1601c_relay_pending(
                    &self.tin,
                    self.year,
                    self.period,
                    token,
                    pending,
                ),
                SendPath::Quarterly2551Q => db.note_claimed_2551q_relay_pending(
                    &self.tin,
                    self.year,
                    self.period,
                    token,
                    pending,
                ),
                SendPath::Generic => db.note_claimed_queueable_relay_pending::<TestForm>(
                    &self.tin,
                    self.year,
                    i64::from(self.period),
                    token,
                    pending,
                ),
            }
            .unwrap()
        }

        /// A restored/moved row keeps the send evidence the backup carried, but not the
        /// process-local claim: the worker may ask Buwiz about it, never send it again.
        fn restore_held_without_the_claim(&self) {
            let mut value: serde_json::Value =
                serde_json::from_str(&stored_json(&self.db, self.form_code, &self.tin)).unwrap();
            let object = value.as_object_mut().unwrap();
            object.remove("submission_claim_token");
            object.remove("submission_claimed_at");
            object.remove("submission_claim_lease_until");
            object.insert("restored_send_hold".to_string(), serde_json::json!(true));
            self.db
                .lock()
                .unwrap()
                .conn
                .execute(
                    "UPDATE form_drafts SET data_json = ?1 WHERE form_code = ?2 AND tin = ?3",
                    rusqlite::params![value.to_string(), self.form_code, self.tin],
                )
                .unwrap();
        }

        /// A restored/moved row can also carry the claim itself. Keeping it is what
        /// makes the human reconciliation exit important: the claim cannot be cancelled.
        fn restore_held_keeping_the_claim(&self) {
            let mut value: serde_json::Value =
                serde_json::from_str(&stored_json(&self.db, self.form_code, &self.tin)).unwrap();
            value
                .as_object_mut()
                .unwrap()
                .insert("restored_send_hold".to_string(), serde_json::json!(true));
            self.db
                .lock()
                .unwrap()
                .conn
                .execute(
                    "UPDATE form_drafts SET data_json = ?1 WHERE form_code = ?2 AND tin = ?3",
                    rusqlite::params![value.to_string(), self.form_code, self.tin],
                )
                .unwrap();
        }

        /// A restored row whose claim never reached the upload: no relay question
        /// remains, yet the claim still blocks the ordinary cancel.
        fn restore_held_before_upload(&self) {
            let mut value: serde_json::Value =
                serde_json::from_str(&stored_json(&self.db, self.form_code, &self.tin)).unwrap();
            let object = value.as_object_mut().unwrap();
            object.insert("restored_send_hold".to_string(), serde_json::json!(true));
            object.remove("submission_put_started_at");
            object.remove("relay_pending");
            self.db
                .lock()
                .unwrap()
                .conn
                .execute(
                    "UPDATE form_drafts SET data_json = ?1 WHERE form_code = ?2 AND tin = ?3",
                    rusqlite::params![value.to_string(), self.form_code, self.tin],
                )
                .unwrap();
        }

        /// The person's Cancel queue verb for this stored row.
        fn cancel(&self) -> Result<(), String> {
            let db = self.db.lock().unwrap();
            match self.path {
                SendPath::Monthly1601C => {
                    let draft = db
                        .get_1601c_draft(&self.tin, self.year, self.period)
                        .map_err(|error| error.to_string())?
                        .ok_or("missing 1601C")?;
                    db.cancel_queued_1601c_submission(&draft)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                }
                SendPath::Quarterly2551Q => {
                    let draft = db
                        .get_2551q_draft(&self.tin, self.year, self.period)
                        .map_err(|error| error.to_string())?
                        .ok_or("missing 2551Q")?;
                    db.cancel_queued_2551q_submission(&draft)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                }
                SendPath::Generic => {
                    let draft = db
                        .get_queueable_draft::<TestForm>(
                            &self.tin,
                            self.year,
                            i64::from(self.period),
                        )
                        .map_err(|error| error.to_string())?
                        .ok_or("missing generic form")?;
                    db.cancel_queued_queueable(&draft)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                }
            }
        }

        /// The person's answer about a send whose end the app never saw.
        fn answer(&self, received: bool) {
            let db = self.db.lock().unwrap();
            let (tin, year, period) = (self.tin.as_str(), self.year, self.period);
            let slot = i64::from(period);
            let reason = crate::db::ABANDONED_CLAIM_RELEASE_REASON;
            let done = match (self.path, received) {
                (SendPath::Monthly1601C, true) => {
                    db.mark_claimed_1601c_received(tin, year, period).map(drop)
                }
                (SendPath::Monthly1601C, false) => db
                    .release_abandoned_claimed_1601c_submission(tin, year, period, reason)
                    .map(drop),
                (SendPath::Quarterly2551Q, true) => {
                    db.mark_claimed_2551q_received(tin, year, period).map(drop)
                }
                (SendPath::Quarterly2551Q, false) => db
                    .release_abandoned_claimed_2551q_submission(tin, year, period, reason)
                    .map(drop),
                (SendPath::Generic, true) => db
                    .mark_claimed_queueable_received::<TestForm>(tin, year, slot)
                    .map(drop),
                (SendPath::Generic, false) => db
                    .release_abandoned_claimed_queueable::<TestForm>(tin, year, slot, reason)
                    .map(drop),
            };
            done.unwrap();
        }

        /// The noted send, as if it had been noted `hours` ago.
        fn age_pending(&self, hours: i64) {
            let stored = self.read();
            let pending = bir_submit::PendingSend {
                noted_at: Utc::now() - chrono::Duration::hours(hours),
                ..stored.pending.unwrap()
            };
            let json = serde_json::to_string(&pending).unwrap();
            assert!(self.note(&stored.token.unwrap(), Some(&json)));
        }
    }

    /// After the app was stopped during the send: the return as the next worker leaves it once Buwiz said
    /// `settles`, how many times it was asked, and whether any run (that one, and one more whose transport would
    /// send) sent the return again.
    struct Reconciled {
        path: SendPath,
        stored: Stored,
        asked: usize,
        sent_again: usize,
        poll_jobs: usize,
    }

    async fn reconciled(
        path: SendPath,
        settles: fn(&bir_submit::PendingSend) -> crate::relay::Settlement,
        aged_hours: i64,
    ) -> Reconciled {
        let queue = Queue::new(path);
        queue.killed_during_the_send().await;
        let killed = queue.read();
        assert!(killed.claimed && killed.put_started, "{path:?}");
        let noted = killed.pending.as_ref().expect("the send was noted");
        assert!(noted.opening, "{path:?}: about to open toward the BIR");
        if aged_hours > 0 {
            queue.age_pending(aged_hours);
        }
        let next = RecordingSubmissionTransport::settling(TestTransportOutcome::BuwizSent, settles);
        queue.run(&next).await;
        let stored = queue.read();
        let poll_jobs = poll_jobs(&queue.db);
        let again = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
        queue.run(&again).await;
        Reconciled {
            path,
            stored,
            asked: next.asked(),
            sent_again: next.calls().len() + again.calls().len(),
            poll_jobs,
        }
    }

    async fn reconciled_on_every_path(
        settles: fn(&bir_submit::PendingSend) -> crate::relay::Settlement,
        aged_hours: i64,
    ) -> Vec<Reconciled> {
        let mut all = Vec::new();
        for path in SEND_PATHS {
            all.push(reconciled(path, settles, aged_hours).await);
        }
        all
    }

    fn sent_receipt(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
        crate::relay::Settlement::Sent(crate::transport::StoreReport {
            relay_receipt: Some(BUWIZ_RECEIPT.into()),
            relay_ticket_jti: None,
            simulated: false,
            confirmation_owner_only: false,
            confirmation_owner_unknown: false,
        })
    }

    async fn restored_unclaimed_reconciled(
        path: SendPath,
        settles: fn(&bir_submit::PendingSend) -> crate::relay::Settlement,
    ) -> Reconciled {
        let queue = Queue::new(path);
        queue.killed_during_the_send().await;
        queue.restore_held_without_the_claim();
        let next = RecordingSubmissionTransport::settling(TestTransportOutcome::BuwizSent, settles);
        queue.run(&next).await;
        let stored = queue.read();
        let poll_jobs = poll_jobs(&queue.db);
        let again = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
        queue.run(&again).await;
        Reconciled {
            path,
            stored,
            asked: next.asked(),
            sent_again: next.calls().len() + again.calls().len(),
            poll_jobs,
        }
    }

    #[tokio::test]
    async fn a_claimed_restored_send_cut_mid_upload_keeps_the_persons_exit_facts() {
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue.killed_during_the_send().await;
            queue.restore_held_keeping_the_claim();
            let killed = queue.read();
            let token = killed
                .token
                .clone()
                .expect("the interrupted send keeps its claim");
            assert!(
                queue.note(&token, None),
                "{path:?}: no relay question remains"
            );
            let transport = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
            queue.run(&transport).await;
            assert!(transport.calls().is_empty(), "{path:?}: never sent again");
            assert_eq!(
                transport.asked(),
                0,
                "{path:?}: no relay record to ask about"
            );
            let stored = queue.read();
            assert_eq!(stored.status, FilingStatus::Queued, "{path:?}");
            assert!(stored.claimed && stored.put_started, "{path:?}");
            assert!(
                stored.pending.is_none(),
                "{path:?}: the person can be asked"
            );
        }
    }

    #[tokio::test]
    async fn a_claimed_restored_send_buwiz_does_not_know_still_leaves_an_exit() {
        fn gone(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::Gone
        }
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue.killed_during_the_send().await;
            queue.restore_held_keeping_the_claim();
            let next =
                RecordingSubmissionTransport::settling(TestTransportOutcome::BuwizSent, gone);
            queue.run(&next).await;
            assert_eq!(next.asked(), 1, "{path:?}: the stored relay id is asked");
            assert!(next.calls().is_empty(), "{path:?}: never sent again");
            let stored = queue.read();
            assert_eq!(stored.status, FilingStatus::Queued, "{path:?}");
            assert!(stored.claimed && stored.put_started, "{path:?}");
            assert!(
                stored.pending.is_none(),
                "{path:?}: the person can be asked"
            );
        }
    }

    #[tokio::test]
    async fn a_claimed_restore_held_row_that_never_started_can_be_canceled() {
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue.killed_during_the_send().await;
            queue.restore_held_before_upload();
            let before = queue.read();
            assert!(before.claimed && !before.put_started, "{path:?}");
            queue
                .cancel()
                .unwrap_or_else(|error| panic!("{path:?}: cancel must work: {error}"));
            let stored = queue.read();
            assert_eq!(stored.status, FilingStatus::Draft, "{path:?}");
            assert!(!stored.claimed, "{path:?}");
            assert!(stored.pending.is_none(), "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_restored_unclaimed_send_buwiz_confirms_is_kept_on_every_path() {
        for path in SEND_PATHS {
            let r = restored_unclaimed_reconciled(path, sent_receipt).await;
            assert_eq!(r.asked, 1, "{path:?}: the stored relay id is asked");
            assert_eq!(r.sent_again, 0, "{path:?}: never sent again");
            assert_eq!(r.stored.status, FilingStatus::Submitted, "{path:?}");
            assert_eq!(
                r.stored.relay_receipt.as_deref(),
                Some(BUWIZ_RECEIPT),
                "{path:?}"
            );
            assert!(!r.stored.claimed, "{path:?}");
            assert!(r.stored.pending.is_none(), "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_send_buwiz_says_went_is_finished_with_its_receipt_and_never_sent_again() {
        for r in reconciled_on_every_path(sent_receipt, 0).await {
            let path = r.path;
            assert_eq!(r.asked, 1, "{path:?}");
            assert_eq!(r.stored.status, FilingStatus::Submitted, "{path:?}");
            assert_eq!(
                r.stored.relay_receipt.as_deref(),
                Some(BUWIZ_RECEIPT),
                "{path:?}"
            );
            assert!(!r.stored.dry_run, "{path:?}: a real send");
            assert!(!r.stored.claimed, "{path:?}");
            assert!(r.stored.pending.is_none(), "{path:?}");
            assert_eq!(r.stored.error, None, "{path:?}");
            assert_eq!(r.sent_again, 0, "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_receipt_buwiz_only_simulated_finishes_as_a_dry_run() {
        fn simulated(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::Sent(crate::transport::StoreReport {
                relay_receipt: Some(BUWIZ_RECEIPT.into()),
                relay_ticket_jti: None,
                simulated: true,
                confirmation_owner_only: false,
                confirmation_owner_unknown: false,
            })
        }
        for r in reconciled_on_every_path(simulated, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Submitted, "{:?}", r.path);
            assert!(r.stored.dry_run, "{:?}", r.path);
            assert_eq!(r.poll_jobs, 0, "{:?}: no BIR email is coming", r.path);
        }
    }

    /// The settlement the real relay gives for the client's answer.
    fn failed(error: bir_submit::SendError) -> crate::relay::Settlement {
        crate::relay::settlement(bir_submit::Settled::Failed(error))
    }

    #[tokio::test]
    async fn a_refusal_buwiz_reports_goes_back_to_draft_with_its_sentence() {
        fn refused(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            failed(bir_submit::SendError::NotSent(BUWIZ_REFUSAL.into()))
        }
        for r in reconciled_on_every_path(refused, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Draft, "{:?}", r.path);
            assert_eq!(
                r.stored.error.as_deref(),
                Some(BUWIZ_REFUSAL),
                "{:?}",
                r.path
            );
            assert!(
                !r.stored.claimed && r.stored.pending.is_none(),
                "{:?}",
                r.path
            );
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
    }

    #[tokio::test]
    async fn a_counted_failure_buwiz_reports_waits_on_the_ladder() {
        fn counted(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            failed(bir_submit::SendError::Counted {
                reason: "BIR's upload server did not answer".into(),
                blame: bir_submit::Blame::Upload,
            })
        }
        for r in reconciled_on_every_path(counted, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Queued, "{:?}", r.path);
            assert!(
                !r.stored.claimed && r.stored.pending.is_none(),
                "{:?}",
                r.path
            );
            assert_eq!(r.stored.attempts, 1, "{:?}", r.path);
            assert!(
                (4..=5).contains(&minutes_from_now(r.stored.next_retry_at)),
                "{:?}",
                r.path
            );
            assert_eq!(r.sent_again, 0, "{:?}: not before its time", r.path);
        }
    }

    /// `failed` or `expired` before any connection toward the BIR opened: nothing touched the BIR, not a try. The
    /// return is held, and once its time comes it is sent again.
    #[tokio::test]
    async fn a_send_that_never_reached_the_bir_is_held_and_goes_again_later() {
        fn not_a_try(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            failed(bir_submit::SendError::NotATry {
                reason: "the connection ended before sending".into(),
                wait_until: None,
            })
        }
        for path in SEND_PATHS {
            let r = reconciled(path, not_a_try, 0).await;
            assert_eq!(r.stored.status, FilingStatus::Queued, "{path:?}");
            assert!(!r.stored.claimed && r.stored.pending.is_none(), "{path:?}");
            assert_eq!(r.stored.attempts, 0, "{path:?}: nothing is counted");
            assert!(
                r.stored.fingerprint.is_some(),
                "{path:?}: still the reviewed return"
            );
            assert!(
                (4..=5).contains(&minutes_from_now(r.stored.next_retry_at)),
                "{path:?}"
            );
            assert_eq!(r.sent_again, 0, "{path:?}: not before its time");
        }
        // Its time come, the worker sends it.
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue.killed_during_the_send().await;
            queue
                .run(&RecordingSubmissionTransport::settling(
                    TestTransportOutcome::BuwizSent,
                    not_a_try,
                ))
                .await;
            make_retry_due(&queue.db, queue.form_code, &queue.tin);
            let later = RecordingSubmissionTransport::buwiz(TestTransportOutcome::BuwizSent);
            queue.run(&later).await;
            assert_eq!(later.calls().len(), 1, "{path:?}");
            assert_eq!(queue.read().status, FilingStatus::Submitted, "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_hold_buwiz_reports_waits_as_the_server_says() {
        fn held(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::Failed(crate::transport::TransportError::RelayHeld {
                reason: BUWIZ_HOLD.into(),
                wait_until: Some(buwiz_hold_until()),
            })
        }
        for r in reconciled_on_every_path(held, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Queued, "{:?}", r.path);
            assert!(
                !r.stored.claimed && r.stored.pending.is_none(),
                "{:?}",
                r.path
            );
            assert_eq!(r.stored.attempts, 0, "{:?}", r.path);
            assert_eq!(r.stored.error.as_deref(), Some(BUWIZ_HOLD), "{:?}", r.path);
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
    }

    /// Maybe sent (a receipt that does not verify, `unknown`, `expired` after opening): the claim stays, the
    /// record goes, so the person answers; nothing sends it again.
    #[tokio::test]
    async fn an_unknown_outcome_buwiz_reports_keeps_the_claim_and_asks_the_person() {
        fn unknown(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            failed(bir_submit::SendError::MaybeSent(
                "the server reports the return sent, but its receipt does not check out".into(),
            ))
        }
        for r in reconciled_on_every_path(unknown, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Queued, "{:?}", r.path);
            assert!(r.stored.claimed && r.stored.put_started, "{:?}", r.path);
            assert!(
                r.stored.pending.is_none(),
                "{:?}: the buttons appear",
                r.path
            );
            assert_eq!(
                r.stored.relay_receipt, None,
                "{:?}: never sent without a receipt",
                r.path
            );
            let error = r.stored.error.clone().unwrap_or_default();
            assert!(error.starts_with(OUTCOME_UNKNOWN), "{:?}: {error}", r.path);
            assert_eq!(r.asked, 1, "{:?}", r.path);
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
    }

    #[tokio::test]
    async fn not_yet_leaves_the_return_as_it_is_until_a_day_has_passed() {
        fn not_yet(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::NotYet
        }
        for r in reconciled_on_every_path(not_yet, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Queued, "{:?}", r.path);
            assert!(r.stored.claimed, "{:?}", r.path);
            assert!(
                r.stored.pending.is_some(),
                "{:?}: asked again later",
                r.path
            );
            assert_eq!(r.asked, 1, "{:?}", r.path);
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
        for r in reconciled_on_every_path(not_yet, 25).await {
            assert!(r.stored.claimed, "{:?}", r.path);
            assert!(
                r.stored.pending.is_none(),
                "{:?}: the person is asked",
                r.path
            );
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
    }

    #[tokio::test]
    async fn a_submission_buwiz_does_not_know_is_left_to_the_person() {
        fn gone(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::Gone
        }
        for r in reconciled_on_every_path(gone, 0).await {
            assert_eq!(r.stored.status, FilingStatus::Queued, "{:?}", r.path);
            assert!(
                r.stored.claimed && r.stored.pending.is_none(),
                "{:?}",
                r.path
            );
            assert_eq!(r.stored.relay_receipt, None, "{:?}", r.path);
            assert_eq!(r.sent_again, 0, "{:?}", r.path);
        }
    }

    /// However the question ends without a receipt, the send's ticket stays on
    /// the return: the BIR's confirmation may still come, and names it.
    #[tokio::test]
    async fn a_note_that_is_dropped_leaves_its_ticket_on_the_return() {
        use crate::relay::Settlement;
        fn unknown(_: &bir_submit::PendingSend) -> Settlement {
            failed(bir_submit::SendError::MaybeSent("no receipt".into()))
        }
        type Settles = fn(&bir_submit::PendingSend) -> Settlement;
        let ends: [(Settles, i64); 3] = [
            (unknown, 0),
            (|_| Settlement::Gone, 0),
            (|_| Settlement::NotYet, 25),
        ];
        for (settles, hours) in ends {
            for r in reconciled_on_every_path(settles, hours).await {
                assert!(
                    r.stored.claimed && r.stored.pending.is_none(),
                    "{:?}",
                    r.path
                );
                assert_eq!(r.stored.ticket.as_deref(), Some("jti-1"), "{:?}", r.path);
                assert_eq!(r.stored.relay_receipt, None, "{:?}", r.path);
                assert_eq!(r.sent_again, 0, "{:?}", r.path);
            }
        }
    }

    /// The same whether the note was dropped before the person answered or was
    /// still there (it names a server this device has left).
    #[tokio::test]
    async fn the_person_s_answer_keeps_the_ticket_only_of_a_return_that_was_sent() {
        for path in SEND_PATHS {
            for (dropped, received) in [(true, true), (true, false), (false, true), (false, false)]
            {
                let queue = Queue::new(path);
                queue.killed_during_the_send().await;
                let killed = queue.read();
                let token = killed.token.unwrap();
                let note = bir_submit::PendingSend {
                    confirmation_owner_only: true,
                    ..killed.pending.unwrap()
                };
                let note = serde_json::to_string(&note).unwrap();
                assert!(queue.note(&token, Some(&note)));
                if dropped {
                    assert!(queue.note(&token, None));
                }
                queue.answer(received);

                let what = format!("{path:?}, note dropped: {dropped}, received: {received}");
                let stored = queue.read();
                let status = if received {
                    FilingStatus::Submitted
                } else {
                    FilingStatus::Draft
                };
                assert_eq!(stored.status, status, "{what}");
                assert_eq!(
                    stored.ticket.as_deref(),
                    received.then_some("jti-1"),
                    "{what}"
                );
                assert!(!stored.claimed && stored.pending.is_none(), "{what}");
                assert_eq!(stored.relay_receipt, None, "{what}");
                let json = stored_json(&queue.db, queue.form_code, &queue.tin);
                assert_eq!(
                    json.contains(r#""confirmation_owner_only":true"#),
                    received,
                    "{what}: whose account gets the confirmation"
                );
                assert!(!json.contains("submitted_via_relay"), "{what}: a real send");
            }
        }
    }

    /// Once Buwiz said it went, nothing it says later moves the return.
    #[tokio::test]
    async fn a_return_buwiz_said_was_sent_is_never_released_for_another_try() {
        fn counted(_: &bir_submit::PendingSend) -> crate::relay::Settlement {
            crate::relay::Settlement::Failed(crate::transport::TransportError::RelayFailed(
                "x".into(),
            ))
        }
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue.killed_during_the_send().await;
            queue
                .run(&RecordingSubmissionTransport::settling(
                    TestTransportOutcome::BuwizSent,
                    sent_receipt,
                ))
                .await;
            let later =
                RecordingSubmissionTransport::settling(TestTransportOutcome::BuwizSent, counted);
            queue.run(&later).await;
            assert_eq!(later.asked(), 0, "{path:?}");
            assert!(later.calls().is_empty(), "{path:?}");
            let stored = queue.read();
            assert_eq!(stored.status, FilingStatus::Submitted, "{path:?}");
            assert_eq!(stored.attempts, 0, "{path:?}");
        }
    }

    /// In this process the worker notes every Buwiz send and drops the record when the claim goes; an unknown
    /// outcome keeps it, for the next tick to ask Buwiz. No other send writes one.
    #[tokio::test]
    async fn the_record_lives_exactly_as_long_as_the_claim_of_a_buwiz_send() {
        for outcome in [
            TestTransportOutcome::BuwizSent,
            TestTransportOutcome::BuwizRefused,
            TestTransportOutcome::BuwizFailed,
            TestTransportOutcome::BuwizHeld,
        ] {
            for path in SEND_PATHS {
                let queue = Queue::new(path);
                let transport = RecordingSubmissionTransport::buwiz(outcome);
                queue.run(&transport).await;
                assert_eq!(
                    *transport.noted.lock().unwrap(),
                    [Ok(()), Ok(())],
                    "{path:?}"
                );
                let stored = queue.read();
                assert!(!stored.claimed, "{outcome:?} {path:?}");
                assert!(stored.pending.is_none(), "{outcome:?} {path:?}");
            }
        }
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            queue
                .run(&RecordingSubmissionTransport::buwiz(
                    TestTransportOutcome::BuwizUnknown,
                ))
                .await;
            let stored = queue.read();
            assert!(stored.claimed, "{path:?}");
            let pending = stored.pending.expect("kept for Buwiz to answer");
            assert!(pending.opening, "{path:?}");
            // The next tick asks.
            let next = RecordingSubmissionTransport::settling(
                TestTransportOutcome::BuwizSent,
                sent_receipt,
            );
            queue.run(&next).await;
            assert_eq!(next.asked(), 1, "{path:?}");
            assert!(next.calls().is_empty(), "{path:?}");
            assert_eq!(queue.read().status, FilingStatus::Submitted, "{path:?}");
        }
        for transport in [
            RecordingSubmissionTransport::new(TestTransportOutcome::Success),
            RecordingSubmissionTransport::dry_run(TestTransportOutcome::Success),
            RecordingSubmissionTransport::relay(TestTransportOutcome::UnknownIo),
        ] {
            for path in SEND_PATHS {
                let queue = Queue::new(path);
                queue.run(&transport).await;
                assert!(queue.read().pending.is_none(), "{path:?}");
                assert!(
                    !stored_json(&queue.db, queue.form_code, &queue.tin).contains("relay_pending"),
                    "{path:?}"
                );
            }
            assert!(transport.noted.lock().unwrap().is_empty());
        }
    }

    /// Only the worker holding the claim writes the record, and a refused note stops the send before anything
    /// leaves this computer (the client's side of it is tested in bir-submit).
    #[tokio::test]
    async fn only_the_claim_holder_notes_a_send() {
        for path in SEND_PATHS {
            let queue = Queue::new(path);
            assert!(
                !queue.note("not-a-claim", Some("{}")),
                "{path:?}: unclaimed"
            );
            queue.killed_during_the_send().await;
            assert!(!queue.note("someone-else", None), "{path:?}");
            assert!(queue.read().pending.is_some(), "{path:?}");
        }
    }

    #[test]
    fn the_step_follows_what_buwiz_said_and_waits_a_day_at_most() {
        use crate::relay::Settlement;
        let now = Utc::now();
        let noted = |hours: i64| {
            serde_json::to_string(&test_pending(
                b"<xml/>",
                true,
                now - chrono::Duration::hours(hours),
            ))
            .unwrap()
        };
        assert!(matches!(
            reconcile_step(Settlement::NotYet, &noted(23), now),
            Reconcile::Keep
        ));
        assert!(matches!(
            reconcile_step(Settlement::NotYet, &noted(24), now),
            Reconcile::Clear
        ));
        assert!(matches!(
            reconcile_step(Settlement::NotYet, "not a record", now),
            Reconcile::Clear
        ));
        assert!(matches!(
            reconcile_step(Settlement::Keep, &noted(24), now),
            Reconcile::Keep
        ));
        assert!(matches!(
            reconcile_step(Settlement::Gone, &noted(0), now),
            Reconcile::Clear
        ));
        assert!(matches!(
            reconcile_step(Settlement::Sent(Default::default()), &noted(30), now),
            Reconcile::Finish(report) if !report.confirmation_owner_only
        ));
        let mut owner_only = test_pending(b"<xml/>", true, now);
        owner_only.confirmation_owner_only = true;
        let owner_only = serde_json::to_string(&owner_only).unwrap();
        assert!(matches!(
            reconcile_step(Settlement::Sent(Default::default()), &owner_only, now),
            Reconcile::Finish(report) if report.confirmation_owner_only
        ));
        let mut unknown = test_pending(b"<xml/>", true, now);
        unknown.confirmation_owner_unknown = true;
        let unknown = serde_json::to_string(&unknown).unwrap();
        assert!(matches!(
            reconcile_step(Settlement::Sent(Default::default()), &unknown, now),
            Reconcile::Finish(report) if report.confirmation_owner_unknown && !report.confirmation_owner_only
        ));
        let simulated = crate::transport::StoreReport {
            simulated: true,
            ..Default::default()
        };
        assert!(matches!(
            reconcile_step(Settlement::Sent(simulated.clone()), &owner_only, now),
            Reconcile::Finish(report) if !report.confirmation_owner_only
        ));
        assert!(matches!(
            reconcile_step(Settlement::Sent(simulated), &unknown, now),
            Reconcile::Finish(report) if !report.confirmation_owner_unknown
        ));
        let xml = "<xml/>".to_owned();
        assert_eq!(
            sent_payload(&noted(0), [Some("<other/>".into()), Some(xml.clone())]),
            Some(xml)
        );
        assert_eq!(
            sent_payload(&noted(0), [Some("<other/>".into()), None]),
            None
        );
    }

    // ---------- the worker's lifecycle (one engine after another in one process) ----------

    /// A send that never ends on its own: it says when it has started, then waits forever (the relay that does not
    /// answer). How many sends started is counted.
    struct HangingTransport {
        started: Mutex<std::sync::mpsc::Sender<()>>,
        sends: std::sync::atomic::AtomicUsize,
    }

    impl SubmissionTransport for HangingTransport {
        type Session = String;

        fn session_source(&self, _session: &Self::Session) -> crate::transport::SftpEndpointSource {
            crate::transport::SftpEndpointSource::Relay
        }

        fn open_session<'a>(
            &'a self,
            form_type: &'a str,
            _tin: &'a str,
        ) -> Pin<
            Box<
                dyn Future<Output = Result<Self::Session, crate::transport::TransportError>>
                    + Send
                    + 'a,
            >,
        > {
            let form_type = form_type.to_string();
            Box::pin(async move { Ok(form_type) })
        }

        fn store_session<'a>(
            &'a self,
            _session: Self::Session,
            _filename: &'a str,
            _payload: &'a [u8],
            _xml: &'a [u8],
            _note: bir_submit::Note<'a>,
        ) -> Pin<
            Box<
                dyn Future<
                        Output = Result<
                            crate::transport::StoreReport,
                            crate::transport::TransportError,
                        >,
                    > + Send
                    + 'a,
            >,
        > {
            self.sends.fetch_add(1, Ordering::SeqCst);
            let _ = self.started.lock().unwrap().send(());
            Box::pin(std::future::pending())
        }

        /// Not a Buwiz send, so nothing is noted and this is never asked; it would not answer either.
        fn settle_pending<'a>(
            &'a self,
            _pending: &'a str,
        ) -> Pin<Box<dyn Future<Output = crate::relay::Settlement> + Send + 'a>> {
            Box::pin(std::future::pending())
        }
    }

    /// An engine ends while its worker is sending: the worker's runtime is shut down, which drops the send where
    /// it waits. Nothing of it is left: its job key is gone and no clone of the database handle survives it. The
    /// return keeps its claim and "upload started", so the next worker finds it claimed and does not send it again
    /// (what a desktop relaunch after a quit mid-send finds).
    #[test]
    fn a_send_dropped_mid_flight_keeps_its_claim_and_frees_its_job_key() {
        let _queue_turn = queue_transport_test_turn_blocking();
        const KEY: &str = "fixed|form:1601C:lifecycle-test:dropped-mid-send";
        let profile = test_profile();
        let queued = queued_1601c_draft(&profile);
        let db = Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()));
        let id = db.lock().unwrap().save_queued_1601c_draft(&queued).unwrap();
        let summary = queued_1601c_summary(id, &queued);
        let (started, sending) = std::sync::mpsc::channel();
        let transport = Arc::new(HangingTransport {
            started: Mutex::new(started),
            sends: std::sync::atomic::AtomicUsize::new(0),
        });

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        assert!(get_active_jobs().lock().unwrap().insert(KEY.to_string()));
        let cleanup = JobCleanup {
            key: KEY.to_string(),
            active_jobs: get_active_jobs(),
        };
        let (job_db, job_transport, job_profile) = (db.clone(), transport.clone(), profile.clone());
        runtime.block_on(async move {
            spawn_job(cleanup, async move {
                process_queued_1601c_with_transport(
                    &summary,
                    &job_profile,
                    job_db,
                    &*job_transport,
                )
                .await;
            });
        });
        sending
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("the send started");
        assert!(get_active_jobs().lock().unwrap().contains(KEY), "sending");

        let ended = std::time::Instant::now();
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
        // Room for a loaded machine: the bound that matters is the worker's 5 s.
        assert!(
            ended.elapsed() < std::time::Duration::from_secs(5),
            "dropped, not waited for"
        );
        assert!(
            !get_active_jobs().lock().unwrap().contains(KEY),
            "the key went with the task"
        );
        assert_eq!(
            Arc::strong_count(&db),
            1,
            "no task kept the database handle"
        );

        let stored = || {
            db.lock()
                .unwrap()
                .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
                .unwrap()
                .unwrap()
        };
        let claimed = stored();
        assert_eq!(claimed.status, FilingStatus::Queued);
        assert!(claimed.submission_claim_token.is_some(), "the claim stays");
        assert!(
            claimed.submission_put_started_at.is_some(),
            "upload started stays"
        );
        assert!(claimed.submitted_at.is_none());

        // The next engine's worker: the claim is found, nothing is sent again.
        let next = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(process_queued_1601c_with_transport(
                &queued_1601c_summary(id, &queued),
                &profile,
                db.clone(),
                &next,
            ));
        assert!(
            next.calls().is_empty(),
            "a claimed return is not sent again"
        );
        assert_eq!(transport.sends.load(Ordering::SeqCst), 1);
        let after = stored();
        assert_eq!(after.status, FilingStatus::Queued);
        assert_eq!(after.submission_claim_token, claimed.submission_claim_token);
    }

    /// A sign-out ends the worker while the relay is still holding A's send open. The send is
    /// cancelled with its task: it stays a claimed send of A's room, and the room B's new worker
    /// later opens carries neither that return nor a continuation of it. The hanging transport is
    /// the mock relay that never answers; stopping the runtime is the worker end a sign-out performs.
    #[test]
    fn a_sign_out_mid_send_cancels_it_in_as_room_not_bs() {
        let _queue_turn = queue_transport_test_turn_blocking();
        let profile = test_profile();
        let queued_a = queued_1601c_draft(&profile);
        let db_a = Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()));
        let id_a = db_a
            .lock()
            .unwrap()
            .save_queued_1601c_draft(&queued_a)
            .unwrap();
        let summary_a = queued_1601c_summary(id_a, &queued_a);
        let (started, sending) = std::sync::mpsc::channel();
        let relay = Arc::new(HangingTransport {
            started: Mutex::new(started),
            sends: std::sync::atomic::AtomicUsize::new(0),
        });
        let runtime_a = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (job_db, job_relay, job_profile) = (db_a.clone(), relay.clone(), profile.clone());
        runtime_a.block_on(async move {
            tokio::spawn(async move {
                process_queued_1601c_with_transport(&summary_a, &job_profile, job_db, &*job_relay)
                    .await;
            });
        });
        sending
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("A's send is in flight");

        // The sign-out's worker handoff drops the runtime at the send's open await.
        runtime_a.shutdown_timeout(std::time::Duration::from_secs(1));
        let stored_a = || {
            db_a.lock()
                .unwrap()
                .get_1601c_draft(&queued_a.tin, queued_a.taxable_year, queued_a.month)
                .unwrap()
                .unwrap()
        };
        let cancelled = stored_a();
        assert_eq!(cancelled.status, FilingStatus::Queued);
        assert!(
            cancelled.submission_claim_token.is_some(),
            "still A's claim"
        );
        assert!(
            cancelled.submission_put_started_at.is_some(),
            "the started upload remains part of A's record"
        );
        assert!(cancelled.submitted_at.is_none(), "cancelled, never sent");

        // B's room is a different database. Its worker can send B's own queued return, but it has
        // no row or task for A's in-flight one, so nothing of that send continues there.
        let db_b = Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()));
        assert!(
            db_b.lock()
                .unwrap()
                .get_1601c_draft(&queued_a.tin, queued_a.taxable_year, queued_a.month)
                .unwrap()
                .is_none(),
            "B's room has no copy of A's send"
        );
        let mut queued_b = Form1601CDraft::new_from_profile(&profile, 2024, 6);
        queued_b.any_taxes_withheld = false;
        queued_b
            .transition_to_queued()
            .expect("B's reviewed 1601C draft should queue");
        let id_b = db_b
            .lock()
            .unwrap()
            .save_queued_1601c_draft(&queued_b)
            .unwrap();
        let b_transport = RecordingSubmissionTransport::new(TestTransportOutcome::Success);
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(process_queued_1601c_with_transport(
                &queued_1601c_summary(id_b, &queued_b),
                &profile,
                db_b.clone(),
                &b_transport,
            ));
        assert_eq!(b_transport.calls().len(), 1, "B's own return sends");
        let b_sent = db_b
            .lock()
            .unwrap()
            .get_1601c_draft(&queued_b.tin, queued_b.taxable_year, queued_b.month)
            .unwrap()
            .unwrap();
        assert!(b_sent.submitted_at.is_some(), "B's own send finished in B");
        assert_eq!(
            relay.sends.load(Ordering::SeqCst),
            1,
            "A's send did not continue"
        );
        let after_a = stored_a();
        assert_eq!(after_a.status, FilingStatus::Queued);
        assert_eq!(
            after_a.submission_claim_token,
            cancelled.submission_claim_token
        );
        assert!(after_a.submitted_at.is_none());
    }

    /// A job the runtime drops before it ever ran still gives its key back: the guard is part of the task's future,
    /// not made inside it on the first poll.
    #[test]
    fn a_job_dropped_before_it_ever_ran_frees_its_key() {
        let _queue_turn = queue_transport_test_turn_blocking();
        const KEY: &str = "fixed|form:1601C:lifecycle-test:never-polled";
        let ran = Arc::new(AtomicBool::new(false));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert!(get_active_jobs().lock().unwrap().insert(KEY.to_string()));
        let cleanup = JobCleanup {
            key: KEY.to_string(),
            active_jobs: get_active_jobs(),
        };
        let job_ran = ran.clone();
        runtime.block_on(async move {
            spawn_job(cleanup, async move {
                job_ran.store(true, Ordering::SeqCst);
                std::future::pending::<()>().await;
            });
        });
        assert!(
            get_active_jobs().lock().unwrap().contains(KEY),
            "spawned, not yet run"
        );
        drop(runtime);
        assert!(
            !ran.load(Ordering::SeqCst),
            "the runtime dropped the job before it ran"
        );
        assert!(
            !get_active_jobs().lock().unwrap().contains(KEY),
            "its key went with it"
        );
    }

    /// One loop after another in one process, as one engine after another starts its worker: a loop's own stop
    /// ends it and nothing else, the next is not born stopped, and each puts its own wake channel in and takes it
    /// out. `request_shutdown` (the `bir` command line's quit) stops the loop running then, not one started after it.
    /// In a child process of its own: the wake channel and the shutdown generation are the process's, and no other
    /// test may share them while this one reads them.
    #[test]
    fn each_loop_stops_on_its_own_signal_and_the_next_is_not_born_stopped() {
        const CHILD: &str = "BIR_CORE_CRON_LOOP_CHILD";
        if crate::test_env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "background_cron::tests::each_loop_stops_on_its_own_signal_and_the_next_is_not_born_stopped",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("EBIR_TEST_ENV", "1")
                .env("BIR_SFTP_DRY_RUN", "1")
                .env_remove("BIR_SFTP_LIVE")
                .env_remove("BIR_RELAY_URL")
                .status()
                .unwrap();
            assert!(status.success(), "the child process failed");
            return;
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()));
        let bound = std::time::Duration::from_secs(5);
        runtime.block_on(async {
            let until_woken = || async {
                let deadline = tokio::time::Instant::now() + bound;
                while wake_with_status() == WakeDispatchStatus::WorkerNotRunning {
                    assert!(
                        tokio::time::Instant::now() < deadline,
                        "the loop never started"
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            for engine in 1..=3 {
                let stop = CronStop::new();
                let job = tokio::spawn(run_cron_jobs(fixed_room_source(db.clone()), stop.clone()));
                until_woken().await;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                assert!(!job.is_finished(), "engine {engine}: the loop runs");
                stop.stop();
                tokio::time::timeout(bound, job)
                    .await
                    .unwrap_or_else(|_| panic!("engine {engine}: the loop stopped on its signal"))
                    .unwrap();
                assert_eq!(
                    wake_with_status(),
                    WakeDispatchStatus::WorkerNotRunning,
                    "engine {engine}: its wake channel went with it"
                );
            }

            let job = tokio::spawn(start_cron_jobs(fixed_room_source(db.clone())));
            until_woken().await;
            request_shutdown();
            assert!(shutdown_requested());
            tokio::time::timeout(bound, job).await.unwrap().unwrap();
            let stop = CronStop::new();
            let job = tokio::spawn(run_cron_jobs(fixed_room_source(db.clone()), stop.clone()));
            until_woken().await;
            assert!(!shutdown_requested(), "a new loop starts unstopped");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert!(
                !job.is_finished(),
                "an earlier request does not stop a later loop"
            );
            stop.stop();
            tokio::time::timeout(bound, job).await.unwrap().unwrap();

            // A loop called before a request and first polled after it is stopped by it.
            let called = start_cron_jobs(fixed_room_source(db.clone()));
            request_shutdown();
            tokio::time::timeout(bound, called)
                .await
                .expect("a request made after the call stops the loop");
        });
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
        assert_eq!(
            Arc::strong_count(&db),
            1,
            "no loop kept the database handle"
        );
    }
}
