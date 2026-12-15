//! The one place in this process that refreshes the saved Buwiz sign-in.
//!
//! The server rotates refresh tokens and ends the whole sign-in when an old
//! refresh token is used again. So every refresh and every write of the saved
//! account in this process happens under [`lock`], and a refresh always starts
//! from the saved account as it is now: the separate `bir-mcp` process can
//! rotate the same saved token at any time.
//!
//! The relay client ([`bir_submit::Submitter`]) asks [`AccountTokens`] for an
//! access token. Tokens are never logged.

use std::sync::{Mutex, MutexGuard};

use crate::cloud_account::{self, CloudError, Http, StoredAccount};

/// An access token that is valid for less than this many seconds is refreshed.
const EXPIRY_MARGIN_SECONDS: i64 = 30;
/// A forced refresh this soon after the last one uses the saved token: another
/// caller has just refreshed it.
const RECENT_REFRESH_SECONDS: i64 = 10;

static ACCOUNT_LOCK: Mutex<()> = Mutex::new(());
type SessionEndedHook = fn(OwnerKey, u64, String);
static SESSION_ENDED: Mutex<Vec<SessionEndedHook>> = Mutex::new(Vec::new());

/// The send's context (revision 5's BUG 3): who the send is for, the session epoch it was
/// spawned in, and — recorded at the token fetch — the credential its access token came from.
/// A late 401 ends exactly that: never the owner, epoch or credential of NOW. The cron, the account verbs and the tests scope it; with none, token work is signed out.
pub struct SendContext {
    /// The owner the task was spawned for.
    pub owner: OwnerKey,
    /// The session epoch at the spawn.
    pub epoch: u64,
    /// The room row of this send is marked practice, whatever the process-wide account flag says.
    pub practice: bool,
    credential: Mutex<Option<String>>,
}

impl SendContext {
    /// The spawn's record: owner and epoch fixed, the credential empty until the token fetch.
    pub fn new(owner: OwnerKey, epoch: u64) -> Arc<Self> {
        Self::new_with_practice(owner, epoch, false)
    }

    /// The spawn's record, with the room row's own practice fact carried beside the account identity.
    pub fn new_with_practice(owner: OwnerKey, epoch: u64, practice: bool) -> Arc<Self> {
        Arc::new(Self {
            owner,
            epoch,
            practice,
            credential: Mutex::new(None),
        })
    }

    /// The token fetch's record: the refresh token of the stored sign-in the access token came
    /// from — the credential a later 401 of this send is about.
    pub fn record_credential(&self, credential: String) {
        *self
            .credential
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(credential);
    }

    /// The recorded credential, if the fetch ran.
    pub fn credential(&self) -> Option<String> {
        self.credential
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

tokio::task_local! {
    /// The send's context, scoped when the send's task is spawned. `session_ended` reads ONLY
    /// this — with no task-local (a caller outside a send) it does nothing and logs, never a
    /// guess built from "now".
    pub static SEND_CONTEXT: Arc<SendContext>;
}

/// The stored sign-in's identity key: the normalised server origin (rooms::room_origin) and the
/// user id. Every owner check in the session world compares this, never the raw server URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerKey {
    pub origin: String,
    pub user_id: String,
}

impl OwnerKey {
    /// The key of a stored sign-in, or None while its server URL does not normalise.
    pub fn of(stored: &StoredAccount) -> Option<OwnerKey> {
        let origin = crate::rooms::room_origin(&stored.server_url).ok()?;
        Some(OwnerKey {
            origin,
            user_id: stored.user_id.clone(),
        })
    }
}

/// F8: who is stored, cached in memory. Filled ONCE at process start by fill_owner_cache; every
/// save and clear of the stored sign-in updates it inside the same account_session::lock()
/// section as the file or keychain write, so a reader never needs the file, the keychain or the
/// account lock. Its own small lock, no I/O.
// F1: the generation is bumped by every cache_owner write, so a closer that read the cache at
// its decision can tell whether a signed_in landed in the gap — a changed generation closes
// nothing. The two travel in one lock so the read is atomic.
static STORED_OWNER: Mutex<(Option<Option<OwnerKey>>, u64)> = Mutex::new((None, 0));

/// Fill the owner cache from the disk — ONCE, at process start, called by session::init (the
/// machine's own boot). Takes the account lock and reads the file and keychain HERE, where no
/// SESSION section can ever be involved, so the cache's readers never have to.
pub fn fill_owner_cache() {
    let owner = {
        let _one = lock();
        cloud_account::load_stored_account()
            .ok()
            .flatten()
            .and_then(|stored| OwnerKey::of(&stored))
    };
    let mut cache = STORED_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.0.is_some() {
        // (4): every engine boot calls init — a refill would write a stale answer back over a
        // sign-out's clear, or refill bir-mcp's owner and hide "signed in elsewhere".
        tracing::debug!("fill_owner_cache skipped: the cache is filled already");
        return;
    }
    *cache = (Some(owner), cache.1);
}

/// The stored sign-in's owner key, or None while nobody is stored — or while the cache was never
/// filled. Never does I/O and never takes the account lock: a keychain read can never reach
/// SESSION through here. An unfilled cache reads as None with a debug log, never as a disk read.
pub fn stored_owner() -> Option<OwnerKey> {
    let cache = STORED_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match cache.0.as_ref() {
        Some(owner) => owner.clone(),
        None => {
            tracing::debug!("stored_owner read before fill_owner_cache: answering None");
            None
        }
    }
}

/// F1: the cache and its generation, atomically. A close path reads this inside the account-lock
/// section where it clears the disk, and compares it under SESSION: only an unchanged
/// (cache, generation) closes, so a signed_in that landed in the gap is never closed behind its
/// back. The cache answer is as stored_owner() reads it: None when unfilled.
pub fn cache_owner_with_generation() -> (Option<OwnerKey>, u64) {
    let cache = STORED_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    (cache.0.as_ref().and_then(|owner| owner.clone()), cache.1)
}

/// The cache's one transition door (F8'): the in-memory answer to "who is stored" changes here
/// and nowhere else. The machine (bir-app-api's session) runs the change inside its SESSION
/// section — persistence first: the disk write already happened under the account lock, outside
/// SESSION, so a crash between the two leaves the disk signed out and the cache refills from it
/// on the next launch, the safe direction. The small cache lock nests inside SESSION.
pub fn cache_owner(owner: Option<OwnerKey>) {
    let mut cache = STORED_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *cache = (Some(owner), cache.1 + 1);
}

/// Forget the filled answer: the next stored_owner() reads the disk again. Tests use it to
/// simulate a relaunch (the crash-window test); production never does.
#[cfg(any(test, feature = "test-support"))]
pub fn reset_owner_cache_for_tests() {
    let mut cache = STORED_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.0 = None;
}

/// Whether the stored sign-in IS this owner (the normalised origin and the user id), read from
/// the cache — no lock of this module's, no I/O (F3c).
pub fn stored_is_owner(owner: &OwnerKey) -> bool {
    stored_owner().as_ref() == Some(owner)
}

/// Save the stored sign-in through the one path: the file and keychain write. The caller holds
/// [`lock`] — every writer of the stored sign-in routes here (the guard test scans for direct
/// cloud_account calls). The OWNER CACHE is not touched here (F8'): the machine sets it inside
/// its SESSION section after the persist — or, for a same-owner refresh, the owner never
/// changes, so the cache is already right.
pub fn save_stored(stored: &StoredAccount) -> Result<(), CloudError> {
    cloud_account::save_stored_account(stored)
}

#[cfg(any(test, feature = "test-support"))]
static FAIL_NEXT_FORGET_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Make the next forget fail before it touches storage: the session machine's retry test.
#[cfg(any(test, feature = "test-support"))]
pub fn fail_next_forget_for_test() {
    FAIL_NEXT_FORGET_FOR_TEST.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Forget the stored sign-in — the file AND the keychain entry — through the one path. The
/// caller holds [`lock`], outside SESSION; the cache's None is the machine's later step.
pub fn forget_stored() -> Result<(), CloudError> {
    #[cfg(any(test, feature = "test-support"))]
    if FAIL_NEXT_FORGET_FOR_TEST.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return Err(CloudError::Unexpected(
            "the test's injected forget failure".into(),
        ));
    }
    cloud_account::forget_stored_account()
}

/// Save the stored sign-in only if the stored owner is still `owner` (§4): a late refresh of a
/// session that has since changed hands writes nothing. The comparison reads the DISK — the
/// stored sign-in loaded under the account lock the caller holds — never the cache: in the
/// sign-out's window the disk is already gone while the cache still shows the owner, and a
/// cache-checked save would write the ended sign-in back (the F8'-window bug). Answers whether
/// the save ran.
#[cfg(any(test, feature = "test-support"))]
pub fn save_stored_if(owner: &OwnerKey, stored: &StoredAccount) -> Result<bool, CloudError> {
    // #648: the check and the write are one locked section in cloud_account — a sign-out in
    // another process cannot slip between them and be overwritten back into existence.
    cloud_account::save_stored_account_if(&owner.user_id, &owner.origin, stored)
}

/// Merge the PROFILE fields of a verb's refresh into the stored sign-in — never its tokens
/// (revision 5's F3): the write runs only while the disk's sign-in is still `owner` AND its
/// refresh token is still `credential`, the exact token the verb loaded before its network
/// calls. A rotation or a newer sign-in in the network window discards the merge, so a spent
/// token never lands back over the newer record. The caller holds [`lock`]. Answers whether
/// the merge ran.
pub fn merge_profile_if(
    owner: &OwnerKey,
    credential: &str,
    user_id: &str,
    email: Option<String>,
    practice: bool,
    offline: bool,
    practice_confirmed_at_unix: Option<i64>,
) -> Result<bool, CloudError> {
    // #648: the check and the write are one locked section — a sign-out landing between
    // them can never be overwritten back into existence by the merge.
    cloud_account::locked_compare_and_save(|current| {
        let current = current?;
        if OwnerKey::of(current).as_ref() != Some(owner) || current.refresh_token != credential {
            return None;
        }
        Some(StoredAccount {
            user_id: user_id.to_string(),
            email,
            practice,
            offline,
            practice_confirmed_at_unix: practice_confirmed_at_unix
                .unwrap_or(current.practice_confirmed_at_unix),
            ..current.clone()
        })
    })
}

/// F2: the merge-or-report in the caller's ONE lock section — never the load-merge-load of the
/// two-section shape, whose gap could empty the disk and answer Online for nobody. Answers
/// false when the disk is empty or the owner changed (the only Gones); the same owner with a
/// newer token merges onto the fresh record and answers true, as does the exact match.
/// The caller holds [`lock`].
pub fn merge_profile_for_owner(
    owner: &OwnerKey,
    credential: &str,
    user_id: &str,
    email: Option<String>,
    practice: bool,
    offline: bool,
    practice_confirmed_at_unix: Option<i64>,
) -> Result<bool, CloudError> {
    // #648: the check and the write are one locked section — a sign-out landing between
    // them can never be overwritten back into existence by the merge. A newer token than
    // `credential` merges onto the fresh record just the same: the merge never writes the
    // spent credential back either way, because the tokens always come from the current
    // record inside the locked section.
    let _ = credential;
    cloud_account::locked_compare_and_save(|current| {
        let current = current?;
        if OwnerKey::of(current).as_ref() != Some(owner) {
            return None;
        }
        Some(StoredAccount {
            user_id: user_id.to_string(),
            email,
            practice,
            offline,
            practice_confirmed_at_unix: practice_confirmed_at_unix
                .unwrap_or(current.practice_confirmed_at_unix),
            ..current.clone()
        })
    })
}

/// Thirty seconds is the freshness bound: a worker revalidates before using the answer, so the
/// bound only covers same-send sequencing and whole-second clock granularity — never the shell's
/// one-minute or five-minute validation cadence. A future or missing timestamp is never fresh.
pub const PRACTICE_CONFIRMED_FRESH_SECONDS: i64 = 30;

pub fn fresh_not_practice(
    stored: &cloud_account::StoredAccount,
    owner: &OwnerKey,
    now: i64,
) -> bool {
    OwnerKey::of(stored).as_ref() == Some(owner)
        && !stored.practice
        && stored.practice_confirmed_at_unix > 0
        && stored.practice_confirmed_at_unix <= now
        && now.saturating_sub(stored.practice_confirmed_at_unix) <= PRACTICE_CONFIRMED_FRESH_SECONDS
}

/// The fail-closed practice decision and whether either source carries practice evidence.
/// No evidence (a not-practice row and a not-practice stored status) stays exactly main's
/// ordinary-account path, fresh or not; evidence requires fresh server-confirmed not-practice
/// to clear it. Another owner's stored status never decides here.
pub fn practice_decision(
    row_practice: bool,
    stored: Option<&cloud_account::StoredAccount>,
    owner: Option<&OwnerKey>,
    now: i64,
) -> (bool, bool) {
    let owned = match (stored, owner) {
        (Some(stored), Some(owner)) if OwnerKey::of(stored).as_ref() == Some(owner) => Some(stored),
        _ => None,
    };
    let evidence = row_practice || owned.is_some_and(|stored| stored.practice);
    if !evidence {
        return (false, false);
    }
    let fresh_clear = owned.is_some_and(|stored| {
        OwnerKey::of(stored)
            .as_ref()
            .is_some_and(|owner| fresh_not_practice(stored, owner, now))
    });
    (!fresh_clear, true)
}

/// Confirm the current account status with `/me` for a send that has practice evidence. The
/// production token path gets an access token and `/me` is merged through the owner-checked
/// compare-and-save. Token rotation alone never renews freshness; only this successful profile
/// merge does, and a missing practice answer is never not-practice proof here.
pub fn confirm_not_practice_for_send(owner: &OwnerKey) -> bool {
    let now = cloud_account::unix_now();
    let Some(stored) = cloud_account::load_stored_account().ok().flatten() else {
        return false;
    };
    if OwnerKey::of(&stored).as_ref() != Some(owner) {
        return false;
    }
    // A send never trusts an already-fresh timestamp without asking the server again: this
    // function's own `/me` answer is the proof. The 30-second window is only for display and
    // room decisions outside the send path; here the checked timestamp was written a moment
    // ago by this same call, so the device clock's absolute correctness is irrelevant.
    let mut http = cloud_account::BlockingHttp::new();
    let Ok(access) = access_token(&mut http, now, false, owner) else {
        return false;
    };
    let Ok((user_id, email, practice)) =
        cloud_account::load_profile_with_practice_presence(&mut http, &stored.server_url, &access)
    else {
        return false;
    };
    let practice = practice.unwrap_or(true);
    let confirmed = cloud_account::unix_now();
    let saved = {
        let _one = lock();
        merge_profile_for_owner(
            owner,
            &stored.refresh_token,
            &user_id,
            email,
            practice,
            false,
            Some(confirmed),
        )
    }
    .unwrap_or(false);
    if !saved {
        return false;
    }
    crate::transport::set_practice_account(practice);
    cloud_account::load_stored_account()
        .ok()
        .flatten()
        .is_some_and(|stored| fresh_not_practice(&stored, owner, cloud_account::unix_now()))
}

/// Clear the stored sign-in through the one sign-out path: the file removal is retried briefly,
/// overwritten with the signed-out sentinel when removal cannot complete, and reported when the
/// sign-in still reads back. The caller holds [`lock`], outside SESSION; the cache's None is the
/// machine's SESSION-section step (F8').
pub fn clear_stored() -> Result<(), CloudError> {
    cloud_account::forget_stored_account()
}

/// Clear the stored sign-in only if its owner is still `owner` (§4): a server-ended session of
/// A's never clears B's sign-in. The comparison reads the DISK, as save_stored_if's does — the
/// cache is the SESSION side's source, never the write side's.
pub fn clear_stored_if(owner: &OwnerKey) -> bool {
    let on_disk = cloud_account::load_stored_account()
        .ok()
        .flatten()
        .and_then(|current| OwnerKey::of(&current));
    if on_disk.as_ref() != Some(owner) {
        return false;
    }
    match clear_stored() {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!("the stored sign-in could not be cleared for its ending owner: {error}");
            false
        }
    }
}

/// Serializes every token refresh and every write of the saved sign-in in this process. Hold it across
/// "read the saved account, call the server, write it back". Blocking; never hold it across an `.await`.
pub fn lock() -> MutexGuard<'static, ()> {
    ACCOUNT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Why no access token is available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    /// No one is signed in, or the server ended the sign-in.
    SignedOut,
    /// The Buwiz server could not be reached. The saved sign-in is unchanged.
    Offline(String),
    /// Anything else, such as a saved account that cannot be read or written.
    Other(String),
}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignedOut => write!(f, "Sign in to send returns."),
            Self::Offline(reason) => write!(f, "The Buwiz server is unreachable ({reason})."),
            Self::Other(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for TokenError {}

/// An access token for the saved sign-in. Takes [`lock`] itself.
/// - No saved account: `SignedOut`.
/// - Not `force` and the saved access token is valid for more than 30 s: that token, no request.
/// - `force` (the server just answered 401 invalid_token) but the saved account was refreshed less than
///   10 s ago (`last_refresh_unix`): that token, no request — another caller already refreshed.
/// - Otherwise refresh with the saved refresh token (`cloud_account::refresh_tokens`), save the new pair
///   (keep user_id/email/practice/server_url; `last_refresh_unix = now`; `offline = false`) and return it.
/// - The server rejects the refresh token (`CloudError::InvalidGrant`): re-read the saved account. If its
///   refresh token is now DIFFERENT from the one just used (another process rotated it), use that record
///   by the same rules, refreshing at most once more. If it is the same, the sign-in has ended: the
///   session-ended hook runs with the failed credential — bir-core never clears anything itself — and
///   the answer is `SignedOut`.
/// - Network failure: `Offline(reason)`; nothing is cleared or changed.
///
/// The owner check of §5.4: a token is answered only for `for_owner` — the owner the send or
/// verb started under. While the stored sign-in is anyone else's, the answer is SignedOut for
/// that owner and NOTHING is cleared and no hook runs.
pub fn access_token(
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
) -> Result<String, TokenError> {
    access_token_with_credential(http, now_unix, force, for_owner).map(|(token, _credential)| token)
}

/// [`access_token`], answering also the credential the token came from: the refresh token of the
/// stored sign-in whose access token this is — the value a send records in its [`SendContext`],
/// so a late 401 is matched against the credential that failed, never against "now".
pub fn access_token_with_credential(
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
) -> Result<(String, String), TokenError> {
    access_token_with_credential_at_epoch(
        http,
        now_unix,
        force,
        for_owner,
        crate::session_epoch::current(),
    )
}

/// [`access_token_with_credential`] for the epoch the caller was spawned in. The epoch travels
/// with the ask onto the blocking thread: re-reading `current()` there would compare a new
/// session with itself after a same-owner re-sign-in in the gap.
pub fn access_token_with_credential_at_epoch(
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
    epoch: u64,
) -> Result<(String, String), TokenError> {
    access_token_rejecting_at_epoch(http, now_unix, force, for_owner, epoch, None)
}

/// [`access_token_with_credential`] naming the access token whose rejection drove this ask
/// (B1): the fast paths never answer it — the rotation must really happen.
pub fn access_token_rejecting(
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
    rejected_access: Option<&str>,
) -> Result<(String, String), TokenError> {
    access_token_rejecting_at_epoch(
        http,
        now_unix,
        force,
        for_owner,
        crate::session_epoch::current(),
        rejected_access,
    )
}

/// [`access_token_rejecting`] for the epoch the caller was spawned in.
pub fn access_token_rejecting_at_epoch(
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
    epoch: u64,
    rejected_access: Option<&str>,
) -> Result<(String, String), TokenError> {
    #[cfg(any(test, feature = "test-support"))]
    note_token_fetch(for_owner);
    access_token_in(
        &SavedAccount,
        http,
        now_unix,
        force,
        for_owner,
        epoch,
        &end_session_for,
        rejected_access,
    )
}

/// The flight key of the keyed single flight (revision 5's (a)): a refresh is one flight per
/// CREDENTIAL — the owner and the exact refresh token being refreshed — so a refresh for an
/// older token never joins or blocks a newer one's, and two asks for one credential always
/// share one network refresh.
#[derive(Clone, PartialEq, Eq, Hash)]
struct FlightKey {
    origin: String,
    user_id: String,
    refresh_token: String,
}

/// What the waiters of a finished flight learn. The leader answers its own result directly;
/// this is for everyone who waited.
#[derive(Clone)]
enum FlightOutcome {
    /// The refresh saved — or the credential rotated underneath it (another process or a newer
    /// flight won). Either way: re-read the stored record and re-evaluate; the answer is there.
    ReRead,
    /// The credential itself was rejected: the sign-in ended. The leader ran the session-ended
    /// hook EXACTLY ONCE for all of the flight's waiters — they only answer SignedOut.
    Ended,
    /// The server was unreachable: nobody signs out, and every waiter answers Offline, as the
    /// leader does.
    Unreachable(String),
    /// Anything but the network — a store failure, the leader's unfinished flight (F6): it
    /// reaches the waiters as the failure it is, never as Offline, which would say the server
    /// could not be reached when nobody knows that.
    Failed(String),
}

/// One in-process refresh flight: the state starts empty (still flying) and is published exactly
/// once, by the leader's guard — even when the leader panics, so no waiter waits forever ((d)).
struct Flight {
    state: Mutex<Option<FlightOutcome>>,
    free: std::sync::Condvar,
}

/// The flights in progress, keyed by their credential ((a)).
static FLIGHTS: std::sync::LazyLock<Mutex<std::collections::HashMap<FlightKey, Arc<Flight>>>> =
    std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

use std::sync::Arc;

/// The leader's publish-on-drop guard ((d)): however the leader leaves its refresh — a save, a
/// rejection, a network error, a panic or a cancellation — the waiters wake with the outcome, or
/// with an error when the leader never wrote one, and the flight leaves the map so the next ask
/// starts fresh. quit and close never touch a flight: they never wait on one ((e)).
struct FlightLeader {
    key: FlightKey,
    flight: Arc<Flight>,
    outcome: Option<FlightOutcome>,
}

impl Drop for FlightLeader {
    fn drop(&mut self) {
        let outcome = self.outcome.take().unwrap_or(FlightOutcome::Failed(
            "the refresh leader left its flight unfinished".into(),
        ));
        *self
            .flight
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(outcome);
        self.flight.free.notify_all();
        FLIGHTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.key);
    }
}

/// Test instrumentation: token fetches counted PER OWNER, so one test's fetch never flakes
/// another's assertion (f7, i5). The key is the owner the fetch was for.
#[cfg(any(test, feature = "test-support"))]
static TOKEN_FETCHES: std::sync::LazyLock<Mutex<std::collections::HashMap<(String, String), u64>>> =
    std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

#[cfg(any(test, feature = "test-support"))]
fn note_token_fetch(owner: &OwnerKey) {
    let mut fetches = TOKEN_FETCHES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *fetches
        .entry((owner.origin.clone(), owner.user_id.clone()))
        .or_insert(0) += 1;
}

/// How many token fetches this process ran for `owner`.
#[cfg(any(test, feature = "test-support"))]
pub fn token_fetches_for(owner: &OwnerKey) -> u64 {
    TOKEN_FETCHES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&(owner.origin.clone(), owner.user_id.clone()))
        .copied()
        .unwrap_or(0)
}

/// What a host does when the sign-in ends outside a user action (rejected refresh, device
/// removed): bir-app-api's GUI registers session::server_ended and its headless daemon registers
/// its own close. Each takes the owner, the epoch the ending acted for and the REFRESH TOKEN the
/// server rejected — the credential the ending is for, so a newer sign-in of even the same owner
/// is never cleared by an old token's 401. Every registered hook runs: the GUI and the daemon are
/// separate processes in production, but one test process exercises both.
pub fn on_session_ended(hook: fn(OwnerKey, u64, String)) {
    SESSION_ENDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(hook);
}

/// The sign-in of `owner` ended at the server (a 401, an InvalidGrant), in the session of
/// `epoch`, on the credential `failed_refresh_token`. bir-core no longer clears anything itself
/// (§4): it ONLY calls the registered hooks — each clears only if the stored credential IS the
/// failed one, and closes only what belongs to it.
pub fn end_session_for(owner: OwnerKey, epoch: u64, failed_refresh_token: String) {
    let hooks = SESSION_ENDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for hook in hooks {
        hook(owner.clone(), epoch, failed_refresh_token.clone());
    }
}

/// The `bir_submit::TokenSource` of this process. `access_token` runs [`access_token`] on
/// `tokio::task::spawn_blocking` with a `cloud_account::BlockingHttp` and `cloud_account::unix_now()`,
/// so no blocking HTTP call runs on an async worker thread. `login` reads the saved account's email
/// without a request (`Some("")` when signed in with no email, `None` when signed out).
/// `session_ended` calls [`end_session`].
pub struct AccountTokens;

impl bir_submit::TokenSource for AccountTokens {
    fn access_token(
        &self,
        force_refresh: bool,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, bir_submit::ClientError>> + Send + '_>,
    > {
        // The account file sits next to the database, whose in-process name is per thread: the blocking
        // thread runs under the name of the thread that asked. The owner and epoch the token is for
        // are the send's captured context, never whoever is stored when the fetch happens: a send of
        // a session that ended answers SignedOut before any token work for the newer sign-in.
        let database = crate::db::capture_database_path_override();
        let device = crate::platform::capture_device_dir_override();
        let context = SEND_CONTEXT.try_with(|context| context.clone()).ok();
        let Some(context) = context else {
            return Box::pin(async move { Err(bir_submit::ClientError::SignedOut) });
        };
        if context.epoch != crate::session_epoch::current() {
            return Box::pin(async move { Err(bir_submit::ClientError::SignedOut) });
        }
        let for_owner = context.owner.clone();
        let context_epoch = context.epoch;
        #[cfg(test)]
        BEFORE_ACCOUNT_BLOCKING_WORK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            .map(|hook| hook());
        Box::pin(async move {
            let answer = tokio::task::spawn_blocking(move || {
                #[cfg(test)]
                ACCOUNT_BLOCKING_ENTRANCES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                device.run(|| {
                    database.run(|| {
                        let mut http = cloud_account::access_token_http();
                        access_token_with_credential_at_epoch(
                            http.as_mut(),
                            cloud_account::unix_now(),
                            force_refresh,
                            &for_owner,
                            context_epoch,
                        )
                    })
                })
            })
            .await
            .map_err(|error| bir_submit::ClientError::Other(error.to_string()))?;
            answer
                .map(|(token, credential)| {
                    context.record_credential(credential);
                    token
                })
                .map_err(|error| match error {
                    TokenError::SignedOut => bir_submit::ClientError::SignedOut,
                    TokenError::Offline(reason) => bir_submit::ClientError::Network(reason),
                    TokenError::Other(message) => bir_submit::ClientError::Account(message),
                })
        })
    }

    fn login(&self) -> Option<String> {
        // §A.5: the user id, not the email — the TIN-list cache is keyed by it, and two sign-ins of
        // one person never share a read across accounts.
        let stored = cloud_account::load_stored_account().ok().flatten()?;
        Some(stored.user_id)
    }

    fn device_key_is_current(&self) -> bool {
        SEND_CONTEXT
            .try_with(|context| context.epoch == crate::session_epoch::current())
            .unwrap_or(true)
    }

    fn forget_device_key_if_current(&self, forget: &dyn Fn()) -> bool {
        // C5: the check AND the forget inside DEVICE_KEY — the epoch is re-checked with the
        // lock held, so a key the newer session registered while this call waited is never
        // deleted by the old session's forget.
        crate::relay::with_device_key_lock(|| {
            if self.device_key_is_current() {
                forget();
                true
            } else {
                false
            }
        })
    }

    fn session_ended(&self) {
        // The server's 401 ended the session of THE SEND'S owner, at the send's epoch, on the
        // credential the send's token came from — all three read from the send's task-local,
        // never from "now": a late 401 of A's send after B signed in names A's owner, A's epoch
        // and A's credential, and every check of the hook's fails for B. With no task-local —
        // a caller outside a send — this does NOTHING and logs; it never falls back to "now".
        let context = SEND_CONTEXT.try_with(|context| context.clone()).ok();
        let Some(context) = context else {
            tracing::warn!("session_ended outside a send's context: nothing is ended");
            return;
        };
        let Some(credential) = context.credential() else {
            tracing::warn!("session_ended with no token fetch recorded: nothing is ended");
            return;
        };
        end_session_for(context.owner.clone(), context.epoch, credential);
    }
}

/// Where the saved account lives. The real one is the keychain and private file of
/// [`cloud_account`]; tests use one in memory.
trait AccountStore {
    fn load(&self) -> Result<Option<StoredAccount>, CloudError>;
    /// The memory stores of the tests use it; production's writes are all compare-and-saves
    /// or explicit sign-ins now.
    #[cfg_attr(not(test), allow(dead_code))]
    fn save(&self, stored: &StoredAccount) -> Result<(), CloudError>;
    /// #648: the check and the write as ONE locked section. The decision closure reads the
    /// current sign-in inside the lock and answers what to write, if anything — a sign-out
    /// in another process can neither slip between check and write nor be overwritten back
    /// into existence by the save.
    fn compare_and_save(
        &self,
        decide: &mut dyn FnMut(Option<&StoredAccount>) -> Option<StoredAccount>,
    ) -> Result<bool, CloudError>;
    /// The memory stores of the tests use it; production's clears route through the public
    /// clear_stored/forget_stored now that end_session is gone.
    #[cfg_attr(not(test), allow(dead_code))]
    fn clear(&self);
}

/// The saved account of [`cloud_account`].
struct SavedAccount;

impl AccountStore for SavedAccount {
    fn load(&self) -> Result<Option<StoredAccount>, CloudError> {
        cloud_account::load_stored_account()
    }

    fn save(&self, stored: &StoredAccount) -> Result<(), CloudError> {
        // The one path: the write and the owner cache's update in the same lock section (the
        // caller of token work holds the lock for this).
        save_stored(stored)
    }

    fn compare_and_save(
        &self,
        decide: &mut dyn FnMut(Option<&StoredAccount>) -> Option<StoredAccount>,
    ) -> Result<bool, CloudError> {
        cloud_account::locked_compare_and_save(decide)
    }

    fn clear(&self) {
        if let Err(error) = clear_stored() {
            tracing::warn!("the stored sign-in could not be cleared: {error}");
        }
    }
}

#[cfg(test)]
thread_local! {
    static BEFORE_ACCOUNT_LOAD_EPOCH_RECHECK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// The same race point for a production-wiring test, where the account load runs on a blocking
/// thread rather than the test's own thread.
#[cfg(test)]
static BEFORE_ACCOUNT_LOAD_EPOCH_RECHECK_GLOBAL: Mutex<Option<Box<dyn FnOnce() + Send>>> =
    Mutex::new(None);

/// The production wiring's race point between AccountTokens' cheap epoch check and the blocking
/// account work it starts.
#[cfg(test)]
static BEFORE_ACCOUNT_BLOCKING_WORK: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);
#[cfg(test)]
static ACCOUNT_BLOCKING_ENTRANCES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
fn account_blocking_entrances() -> u64 {
    ACCOUNT_BLOCKING_ENTRANCES.load(std::sync::atomic::Ordering::SeqCst)
}

/// [`access_token`] against `store` — the D2 restructure (§4): the lock is held only for the
/// file reads and writes, NEVER across the network refresh, and never while waiting on another
/// refresh's flight ((b): a waiter holds no account_session, SESSION or DEVICE_KEY lock, and the
/// leader holds none of them across the network). The owner check comes first: a stored sign-in
/// that is not `for_owner` answers SignedOut for that owner with no clear and no hook.
///
/// The keyed single flight ((a)–(c)): one flight per credential — the owner and the exact
/// refresh token. A second ask for the SAME credential waits on the flight, never on the account
/// lock, and takes the leader's outcome: a save means re-read, a rejection means SignedOut (the
/// leader ran the session-ended hook exactly once for everyone), a network error is every
/// waiter's answer and signs nobody out. A refresh for a different — older or newer — credential
/// is its own flight and never joins nor blocks this one's.
#[allow(clippy::too_many_arguments)]
fn access_token_in(
    store: &dyn AccountStore,
    http: &mut dyn Http,
    now_unix: i64,
    force: bool,
    for_owner: &OwnerKey,
    epoch: u64,
    ended: &dyn Fn(OwnerKey, u64, String),
    rejected_access: Option<&str>,
) -> Result<(String, String), TokenError> {
    let mut retried = false;
    // F6: every re-read of this loop is bounded — a flight that keeps rotating under the ask
    // fails rather than spins. At most 2 more tries after the first evaluation.
    const MAX_REREADS: u32 = 2;
    let mut rereads = 0u32;
    loop {
        // The load under the lock — the fast paths (a valid token, a just-refreshed one)
        // never leave it.
        let mut stored = {
            let _one = lock();
            #[cfg(test)]
            {
                BEFORE_ACCOUNT_LOAD_EPOCH_RECHECK
                    .with(|hook| hook.borrow_mut().take().map(|hook| hook()));
                BEFORE_ACCOUNT_LOAD_EPOCH_RECHECK_GLOBAL
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take()
                    .map(|hook| hook());
            }
            // AL4: the epoch is re-read under the account lock, after the first cheap check.
            // A same-owner re-sign-in in that gap must not hand the new epoch's token to the old send.
            if crate::session_epoch::current() != epoch {
                return Err(TokenError::SignedOut);
            }
            match store.load() {
                Ok(Some(stored)) => stored,
                Ok(None) => return Err(TokenError::SignedOut),
                Err(error) => return Err(TokenError::Other(error.to_string())),
            }
        };
        // The owner check at every step (I5): the stored sign-in is not this send's owner →
        // SignedOut for that owner, and nothing of the new owner's is touched.
        let owner = match OwnerKey::of(&stored) {
            Some(owner) => owner,
            None => return Err(TokenError::SignedOut),
        };
        if owner != *for_owner {
            return Err(TokenError::SignedOut);
        }
        // B1: a fast path never answers the REJECTED access token — a force driven by its
        // rejection would loop the same 401 into a sign-out. The recency twin is skipped just
        // the same: within ten seconds of a rotation the server can already have revoked the
        // access token it made, and the rejection is fresher evidence than the clock.
        let is_rejected = |stored: &StoredAccount| {
            rejected_access.is_some_and(|rejected| stored.access_token == rejected)
        };
        if !force
            && stored.access_expires_at_unix > now_unix.saturating_add(EXPIRY_MARGIN_SECONDS)
            && !is_rejected(&stored)
        {
            let credential = stored.refresh_token.clone();
            return Ok((stored.access_token, credential));
        }
        if force
            && now_unix.saturating_sub(stored.last_refresh_unix) < RECENT_REFRESH_SECONDS
            && !is_rejected(&stored)
        {
            let credential = stored.refresh_token.clone();
            return Ok((stored.access_token, credential));
        }
        // The keyed flight: join the credential's flight or become its leader. The map lock is
        // never held while waiting or networking.
        let key = FlightKey {
            origin: owner.origin.clone(),
            user_id: owner.user_id.clone(),
            refresh_token: stored.refresh_token.clone(),
        };
        let mut leader = {
            let mut flights = FLIGHTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(flight) = flights.get(&key) {
                let flight = Arc::clone(flight);
                drop(flights);
                // The wait with NO lock of any kind held ((b)).
                let outcome = {
                    let mut state = flight
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    while state.is_none() {
                        state = flight
                            .free
                            .wait(state)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                    }
                    state.clone().expect("published")
                };
                match outcome {
                    // Re-read and re-evaluate: the leader's save — or the rotation it met —
                    // is in the record now — bounded like every re-read of this loop (F6).
                    FlightOutcome::ReRead => {
                        rereads += 1;
                        if rereads > MAX_REREADS {
                            return Err(TokenError::Other(
                                "the saved Buwiz sign-in keeps changing; try again".into(),
                            ));
                        }
                        continue;
                    }
                    // The credential was rejected. The leader ran the hook exactly once ((c)).
                    FlightOutcome::Ended => return Err(TokenError::SignedOut),
                    FlightOutcome::Unreachable(reason) => {
                        return Err(TokenError::Offline(reason));
                    }
                    FlightOutcome::Failed(reason) => return Err(TokenError::Other(reason)),
                }
            }
            let flight = Arc::new(Flight {
                state: Mutex::new(None),
                free: std::sync::Condvar::new(),
            });
            flights.insert(key.clone(), Arc::clone(&flight));
            drop(flights);
            FlightLeader {
                key,
                flight,
                outcome: None,
            }
        };
        // The leader's re-read under the lock: the record may have changed since the first
        // load, before the flight was taken.
        {
            let _one = lock();
            match store.load() {
                Ok(Some(again)) => stored = again,
                Ok(None) => {
                    leader.outcome = Some(FlightOutcome::ReRead);
                    return Err(TokenError::SignedOut);
                }
                Err(error) => {
                    leader.outcome = Some(FlightOutcome::Failed(error.to_string()));
                    return Err(TokenError::Other(error.to_string()));
                }
            }
        }
        if OwnerKey::of(&stored).as_ref() != Some(for_owner) {
            leader.outcome = Some(FlightOutcome::ReRead);
            return Err(TokenError::SignedOut);
        }
        if stored.refresh_token != leader.key.refresh_token {
            // The credential rotated while the flight was being taken: this flight's refresh
            // would burn a token nobody holds. Re-read and start over — bounded (F6).
            leader.outcome = Some(FlightOutcome::ReRead);
            rereads += 1;
            if rereads > MAX_REREADS {
                return Err(TokenError::Other(
                    "the saved Buwiz sign-in keeps changing; try again".into(),
                ));
            }
            continue;
        }
        if !force
            && stored.access_expires_at_unix > now_unix.saturating_add(EXPIRY_MARGIN_SECONDS)
            && !is_rejected(&stored)
        {
            leader.outcome = Some(FlightOutcome::ReRead);
            let credential = stored.refresh_token.clone();
            return Ok((stored.access_token, credential));
        }
        if force
            && now_unix.saturating_sub(stored.last_refresh_unix) < RECENT_REFRESH_SECONDS
            && !is_rejected(&stored)
        {
            leader.outcome = Some(FlightOutcome::ReRead);
            let credential = stored.refresh_token.clone();
            return Ok((stored.access_token, credential));
        }
        // The network refresh with NO LOCK (D2): the lock is never held across it.
        match cloud_account::refresh_tokens(http, &stored.server_url, &stored.refresh_token) {
            Ok(tokens) => {
                let next = StoredAccount {
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at_unix: now_unix.saturating_add(tokens.expires_in.max(1)),
                    offline: false,
                    last_refresh_unix: now_unix,
                    ..stored.clone()
                };
                // save_stored_if, under the lock: the FRESH record's owner decides — the
                // stored sign-in may have changed hands during the unlocked network call. A
                // mismatch discards the refreshed tokens.
                let saved = {
                    let _one = lock();
                    // #648: the check and the write are ONE locked section through
                    // compare_and_save — a sign-out landing between them is impossible, so
                    // the refreshed tokens can never write a signed-out account back.
                    // [R6a]/(15): the CAS is on (owner, the loaded refresh token) — a
                    // same-owner rotation in the network window is a mismatch too, or this
                    // save would clobber the newer rotation with spent tokens.
                    store
                        .compare_and_save(&mut |fresh| {
                            let fresh = fresh?;
                            if OwnerKey::of(fresh).as_ref() != Some(for_owner)
                                || fresh.refresh_token != stored.refresh_token
                            {
                                return None;
                            }
                            Some(StoredAccount {
                                access_token: next.access_token.clone(),
                                refresh_token: next.refresh_token.clone(),
                                access_expires_at_unix: next.access_expires_at_unix,
                                offline: false,
                                last_refresh_unix: now_unix,
                                ..fresh.clone()
                            })
                        })
                        .map_err(|error| TokenError::Other(error.to_string()))?
                };
                // Saved or discarded, the record is the answer now: everyone re-reads.
                leader.outcome = Some(FlightOutcome::ReRead);
                if !saved {
                    return Err(TokenError::SignedOut);
                }
                let credential = next.refresh_token.clone();
                return Ok((next.access_token, credential));
            }
            Err(CloudError::Network(reason)) => {
                // (c): a network error signs nobody out — not the leader, not a waiter.
                leader.outcome = Some(FlightOutcome::Unreachable(reason.clone()));
                return Err(TokenError::Offline(reason));
            }
            Err(CloudError::InvalidGrant) => {
                let used = stored.refresh_token.clone();
                // The re-check, a short locked read: another process may have rotated the token.
                let again = {
                    let _one = lock();
                    store.load()
                };
                match again {
                    Ok(Some(again)) if again.refresh_token != used => {
                        if retried {
                            leader.outcome = Some(FlightOutcome::Failed(
                                "the saved Buwiz sign-in keeps changing".into(),
                            ));
                            return Err(TokenError::Other(
                                "the saved Buwiz sign-in keeps changing; try again".into(),
                            ));
                        }
                        retried = true;
                        // The rotation is in the record: everyone — the waiters and, next
                        // loop, the leader — re-reads and starts over on the new credential.
                        leader.outcome = Some(FlightOutcome::ReRead);
                        continue;
                    }
                    Ok(Some(_)) => {
                        // The same refresh token the server just rejected: the sign-in has
                        // ended. The hook runs ONCE here, the leader, never per waiter ((c)) —
                        // and it carries the failed credential, so a newer sign-in of even the
                        // same owner is never cleared by it (revision 5's A).
                        leader.outcome = Some(FlightOutcome::Ended);
                        ended(owner, epoch, used);
                        return Err(TokenError::SignedOut);
                    }
                    // Another process signed out in the meantime: the disk is empty already.
                    // The hook decides — under revision 5's credential matching an empty disk
                    // holds no matching credential, so nothing is cleared and nothing closes.
                    Ok(None) => {
                        leader.outcome = Some(FlightOutcome::Ended);
                        ended(owner, epoch, used);
                        return Err(TokenError::SignedOut);
                    }
                    Err(error) => {
                        leader.outcome = Some(FlightOutcome::Failed(error.to_string()));
                        return Err(TokenError::Other(error.to_string()));
                    }
                }
            }
            Err(error) => {
                leader.outcome = Some(FlightOutcome::Failed(error.to_string()));
                return Err(TokenError::Other(error.to_string()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_account::{HttpRequest, HttpResponse};
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};

    const SERVER: &str = "http://localhost:3008";

    /// The saved account, in memory.
    #[derive(Default)]
    struct MemoryStore {
        account: Mutex<Option<StoredAccount>>,
        saves: AtomicUsize,
        clears: AtomicUsize,
    }

    impl MemoryStore {
        fn with(account: StoredAccount) -> Self {
            Self {
                account: Mutex::new(Some(account)),
                ..Self::default()
            }
        }

        fn current(&self) -> Option<StoredAccount> {
            self.account.lock().unwrap().clone()
        }
    }

    impl AccountStore for MemoryStore {
        fn load(&self) -> Result<Option<StoredAccount>, CloudError> {
            Ok(self.current())
        }

        fn save(&self, stored: &StoredAccount) -> Result<(), CloudError> {
            self.saves.fetch_add(1, Ordering::SeqCst);
            *self.account.lock().unwrap() = Some(stored.clone());
            Ok(())
        }

        fn compare_and_save(
            &self,
            decide: &mut dyn FnMut(Option<&StoredAccount>) -> Option<StoredAccount>,
        ) -> Result<bool, CloudError> {
            let mut account = self.account.lock().unwrap();
            let Some(next) = decide(account.as_ref()) else {
                return Ok(false);
            };
            self.saves.fetch_add(1, Ordering::SeqCst);
            *account = Some(next);
            Ok(true)
        }

        fn clear(&self) {
            self.clears.fetch_add(1, Ordering::SeqCst);
            *self.account.lock().unwrap() = None;
        }
    }

    /// A token endpoint that hands out one-time refresh tokens and rejects a
    /// reused or unknown one, as the real server does.
    struct FakeServer {
        state: Mutex<ServerState>,
        requests: AtomicUsize,
    }

    struct ServerState {
        live: HashSet<String>,
        issued: usize,
    }

    impl FakeServer {
        fn new(live: &[&str]) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(ServerState {
                    live: live.iter().map(|token| token.to_string()).collect(),
                    issued: 0,
                }),
                requests: AtomicUsize::new(0),
            })
        }

        fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }
    }

    struct FakeHttp(Arc<FakeServer>);

    impl Http for FakeHttp {
        fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
            let server = &self.0;
            server.requests.fetch_add(1, Ordering::SeqCst);
            assert_eq!(request.url, format!("{SERVER}/oauth/token"));
            let used = request
                .body
                .split('&')
                .find_map(|pair| pair.strip_prefix("refresh_token="))
                .map(|token| urlencoding::decode(token).unwrap().into_owned())
                .unwrap_or_default();
            let mut state = server.state.lock().unwrap();
            if !state.live.remove(&used) {
                return Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"invalid_grant"}"#.into(),
                });
            }
            state.issued += 1;
            let next = format!("refresh-{}", state.issued);
            state.live.insert(next.clone());
            Ok(HttpResponse {
                status: 200,
                body: format!(
                    r#"{{"access_token":"access-{}","refresh_token":"{next}","expires_in":900}}"#,
                    state.issued
                ),
            })
        }
    }

    struct Unreachable(usize);

    impl Http for Unreachable {
        fn exchange(&mut self, _: &HttpRequest) -> Result<HttpResponse, CloudError> {
            self.0 += 1;
            Err(CloudError::Network("connection refused".into()))
        }
    }

    /// The tests' one turn: the flight map is process-global BY DESIGN — production has exactly
    /// one stored sign-in — so two tests refreshing at once would join each other's flights.
    /// Serialise them instead; each is fast.
    static TURN: Mutex<()> = Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn account(access_expires_at_unix: i64, last_refresh_unix: i64) -> StoredAccount {
        StoredAccount {
            server_url: SERVER.into(),
            access_token: "access-0".into(),
            refresh_token: "refresh-0".into(),
            access_expires_at_unix,
            user_id: "user-1".into(),
            email: Some("filer@example.test".into()),
            offline: true,
            last_refresh_unix,
            practice: true,
            practice_confirmed_at_unix: 0,
        }
    }

    fn test_owner() -> OwnerKey {
        OwnerKey::of(&account(0, 0)).expect("the test account normalises")
    }

    fn ask(
        store: &MemoryStore,
        http: &mut dyn Http,
        now: i64,
        force: bool,
        hook_runs: &AtomicUsize,
    ) -> Result<String, TokenError> {
        access_token_in(
            store,
            http,
            now,
            force,
            &test_owner(),
            crate::session_epoch::current(),
            &|_, _, _| {
                hook_runs.fetch_add(1, Ordering::SeqCst);
            },
            None,
        )
        .map(|(token, _credential)| token)
    }

    /// (15)/[R6a]: the leader's save is a CAS on (owner, the loaded refresh token) — a same-owner
    /// rotation landing in the network window makes the save discard, never clobber the newer
    /// rotation with the spent tokens the flight just burned.
    struct RotatingHttp<'a> {
        inner: FakeHttp,
        store: &'a MemoryStore,
    }

    impl Http for RotatingHttp<'_> {
        fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
            let answer = self.inner.exchange(request);
            if answer.is_ok() {
                // Another process rotated mid-flight: same owner, a newer refresh token.
                let mut rotated = account(0, 0);
                rotated.refresh_token = "refresh-other".into();
                rotated.access_token = "access-other".into();
                *self.store.account.lock().unwrap() = Some(rotated);
            }
            answer
        }
    }

    #[test]
    fn a_rotation_in_the_network_window_is_never_clobbered() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::with(account(0, 0));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let mut http = RotatingHttp {
            inner: FakeHttp(server),
            store: &store,
        };
        let answer = access_token_in(
            &store,
            &mut http,
            1_000,
            true,
            &test_owner(),
            crate::session_epoch::current(),
            &|_, _, _| {
                hook.fetch_add(1, Ordering::SeqCst);
            },
            None,
        );
        // The save discards: the flight's answer is SignedOut for the stale credential…
        assert_eq!(answer.map(|pair| pair.0), Err(TokenError::SignedOut));
        // …and the disk still holds the newer rotation — never the spent tokens back.
        let current = store.current().expect("the rotation survives");
        assert_eq!(
            current.refresh_token, "refresh-other",
            "the leader's save clobbered a newer rotation"
        );
        assert_eq!(current.access_token, "access-other");
    }

    #[test]
    fn not_signed_in_is_signed_out_with_no_request() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::default();
        let server = FakeServer::new(&[]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, false, &hook);
        assert_eq!(answer, Err(TokenError::SignedOut));
        assert_eq!(server.requests(), 0);
        assert_eq!(hook.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_fresh_token_is_returned_without_a_request() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::with(account(2_000, 500));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, false, &hook);
        assert_eq!(answer.as_deref(), Ok("access-0"));
        assert_eq!(server.requests(), 0);
        assert_eq!(store.saves.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn an_expired_token_refreshes_and_saves_the_rotated_pair() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        // Valid for only 20 s more: inside the 30 s margin.
        let store = MemoryStore::with(account(1_020, 500));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, false, &hook);
        assert_eq!(answer.as_deref(), Ok("access-1"));
        assert_eq!(server.requests(), 1);
        let saved = store.current().expect("still signed in");
        assert_eq!(saved.access_token, "access-1");
        assert_eq!(saved.refresh_token, "refresh-1");
        assert_eq!(saved.access_expires_at_unix, 1_900);
        assert_eq!(saved.last_refresh_unix, 1_000);
        assert!(!saved.offline);
        assert_eq!(saved.user_id, "user-1");
        assert_eq!(saved.email.as_deref(), Some("filer@example.test"));
        assert!(saved.practice);
        assert_eq!(saved.server_url, SERVER);
    }

    #[test]
    fn force_refreshes_a_token_that_is_still_valid() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::with(account(5_000, 500));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, true, &hook);
        assert_eq!(answer.as_deref(), Ok("access-1"));
        assert_eq!(server.requests(), 1);
        assert_eq!(store.current().unwrap().refresh_token, "refresh-1");
    }

    #[test]
    fn force_right_after_a_refresh_makes_no_request() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::with(account(1_900, 995));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, true, &hook);
        assert_eq!(answer.as_deref(), Ok("access-0"));
        assert_eq!(server.requests(), 0);
        assert_eq!(store.saves.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_rejected_refresh_with_the_same_saved_token_ends_the_sign_in() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = MemoryStore::with(account(0, 0));
        // The server no longer knows refresh-0.
        let server = FakeServer::new(&[]);
        let hook = AtomicUsize::new(0);
        let answer = ask(&store, &mut FakeHttp(server.clone()), 1_000, false, &hook);
        assert_eq!(answer, Err(TokenError::SignedOut));
        assert_eq!(server.requests(), 1);
        // §4: bir-core clears nothing itself — the hook (the machine's server_ended) owns the
        // clear. What this layer owes: the hook, once, with the owner and the epoch.
        assert!(
            store.current().is_some(),
            "the record is the hook's to clear"
        );
        assert_eq!(hook.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_rejected_refresh_after_another_process_rotated_uses_the_new_record() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        /// Before the token request, another process rotates the saved token.
        struct RotatedMeanwhile {
            server: Arc<FakeServer>,
            store: Arc<MemoryStore>,
            done: bool,
        }
        impl Http for RotatedMeanwhile {
            fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
                if !self.done {
                    self.done = true;
                    let mut other = FakeHttp(self.server.clone());
                    let saved = self.store.current().unwrap();
                    let tokens =
                        cloud_account::refresh_tokens(&mut other, SERVER, &saved.refresh_token)
                            .unwrap();
                    *self.store.account.lock().unwrap() = Some(StoredAccount {
                        access_token: tokens.access_token,
                        refresh_token: tokens.refresh_token,
                        access_expires_at_unix: 1_000 + tokens.expires_in,
                        last_refresh_unix: 998,
                        ..saved
                    });
                }
                FakeHttp(self.server.clone()).exchange(request)
            }
        }

        let store = Arc::new(MemoryStore::with(account(0, 0)));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let mut http = RotatedMeanwhile {
            server: server.clone(),
            store: store.clone(),
            done: false,
        };
        let answer = ask(&store, &mut http, 1_000, false, &hook);
        assert_eq!(
            answer.as_deref(),
            Ok("access-1"),
            "the other process's fresh token"
        );
        // Ours (rejected) and the other process's: none more.
        assert_eq!(server.requests(), 2);
        assert_eq!(store.clears.load(Ordering::SeqCst), 0);
        assert_eq!(hook.load(Ordering::SeqCst), 0);
        assert_eq!(store.current().unwrap().refresh_token, "refresh-1");
    }

    #[test]
    fn a_network_failure_is_offline_and_changes_nothing() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let before = account(0, 400);
        let store = MemoryStore::with(before.clone());
        let hook = AtomicUsize::new(0);
        let mut http = Unreachable(0);
        let answer = ask(&store, &mut http, 1_000, false, &hook);
        assert_eq!(
            answer,
            Err(TokenError::Offline("connection refused".into()))
        );
        assert_eq!(http.0, 1);
        let after = store.current().expect("still signed in");
        assert_eq!(after.encode().unwrap(), before.encode().unwrap());
        assert_eq!(store.saves.load(Ordering::SeqCst), 0);
        assert_eq!(store.clears.load(Ordering::SeqCst), 0);
        assert_eq!(hook.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn two_threads_asking_at_once_make_one_refresh_request() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = Arc::new(MemoryStore::with(account(0, 0)));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(2));
        let askers: Vec<_> = (0..2)
            .map(|_| {
                let (store, server, hook, start) =
                    (store.clone(), server.clone(), hook.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    ask(&store, &mut FakeHttp(server), 1_000, false, &hook)
                })
            })
            .collect();
        for asker in askers {
            assert_eq!(asker.join().unwrap().as_deref(), Ok("access-1"));
        }
        assert_eq!(server.requests(), 1);
        assert_eq!(hook.load(Ordering::SeqCst), 0);
        assert_eq!(store.current().unwrap().refresh_token, "refresh-1");
    }

    /// (a): the flight is keyed by the credential — refreshes for DIFFERENT credentials are
    /// different flights and never join nor block each other. The barriered server answers only
    /// once BOTH requests are inside it, so a serializing flight would deadlock here (the
    /// bounded join is the failure margin).
    #[test]
    fn flights_are_keyed_by_the_credential() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        struct BarrierHttp(Arc<Barrier>);
        impl Http for BarrierHttp {
            fn exchange(&mut self, _request: &HttpRequest) -> Result<HttpResponse, CloudError> {
                // Both requests must be inside the network at once for either to answer.
                self.0.wait();
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-new","refresh_token":"refresh-new","expires_in":900}"#.into(),
                })
            }
        }
        let barrier = Arc::new(Barrier::new(2));
        let hook = Arc::new(AtomicUsize::new(0));
        // Two owners, two stores, two credentials.
        let store_a = Arc::new(MemoryStore::with(account(0, 0)));
        let mut account_b = account(0, 0);
        account_b.user_id = "user-2".into();
        account_b.refresh_token = "refresh-other".into();
        let store_b = Arc::new(MemoryStore::with(account_b));
        let owner_a = test_owner();
        let owner_b = OwnerKey {
            origin: owner_a.origin.clone(),
            user_id: "user-2".into(),
        };
        let start = Arc::new(Barrier::new(2));
        let mut joins = Vec::new();
        for (store, owner) in [(store_a, owner_a), (store_b, owner_b)] {
            let (barrier, hook, start) = (barrier.clone(), hook.clone(), start.clone());
            joins.push(std::thread::spawn(move || {
                start.wait();
                let mut http = BarrierHttp(barrier);
                let hook2 = hook.clone();
                access_token_in(
                    &*store,
                    &mut http,
                    1_000,
                    false,
                    &owner,
                    crate::session_epoch::current(),
                    &move |_, _, _| {
                        hook2.fetch_add(1, Ordering::SeqCst);
                    },
                    None,
                )
                .map(|(token, _credential)| token)
            }));
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for join in joins {
                let _ = sender.send(join.join().unwrap());
            }
        });
        for _ in 0..2 {
            let answer = receiver
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("the two credentials' flights ran concurrently — a shared flight would deadlock");
            assert_eq!(answer.as_deref(), Ok("access-new"));
        }
        assert_eq!(hook.load(Ordering::SeqCst), 0);
    }

    /// (a), the rotated case scripted explicitly: the leader is parked refreshing T1; the store
    /// rotates to T2 by another path; the next refresh — for T2 now — must NOT join T1's flight.
    /// It leads its own, and its network call arrives while T1's is still parked.
    #[test]
    fn a_rotation_starts_a_newer_credential_its_own_flight() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        // The leader's http parks inside the network call until released.
        struct ParkedHttp {
            inside: std::sync::mpsc::Sender<()>,
            go: std::sync::mpsc::Receiver<()>,
        }
        impl Http for ParkedHttp {
            fn exchange(&mut self, _request: &HttpRequest) -> Result<HttpResponse, CloudError> {
                let _ = self.inside.send(());
                let _ = self.go.recv();
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-t1","refresh_token":"refresh-t1-next","expires_in":900}"#.into(),
                })
            }
        }
        // The newer refresh's http announces its arrival and answers at once.
        struct AnnouncingHttp(std::sync::mpsc::Sender<()>);
        impl Http for AnnouncingHttp {
            fn exchange(&mut self, _request: &HttpRequest) -> Result<HttpResponse, CloudError> {
                let _ = self.0.send(());
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-t2","refresh_token":"refresh-t2-next","expires_in":900}"#.into(),
                })
            }
        }
        let mut account = account(0, 0);
        account.refresh_token = "refresh-t1".into();
        let store = Arc::new(MemoryStore::with(account));
        let hook = Arc::new(AtomicUsize::new(0));
        let (inside_sender, inside_receiver) = std::sync::mpsc::channel();
        let (go_sender, go_receiver) = std::sync::mpsc::channel();
        let (leader_store, leader_hook) = (store.clone(), hook.clone());
        let leader = std::thread::spawn(move || {
            let mut http = ParkedHttp {
                inside: inside_sender,
                go: go_receiver,
            };
            ask(&leader_store, &mut http, 1_000, false, &leader_hook)
        });
        inside_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the leader is parked inside T1's refresh");
        // The rotation by another path: the stored sign-in now holds T2, still expired.
        {
            let mut rotated = store.current().unwrap();
            rotated.refresh_token = "refresh-t2".into();
            rotated.access_token = "access-stale".into();
            rotated.access_expires_at_unix = 0;
            store.save(&rotated).unwrap();
        }
        // The newer ask: it reads T2, and T2's refresh must be its own flight — its network
        // call arrives while T1's is still parked.
        let (arrived_sender, arrived_receiver) = std::sync::mpsc::channel();
        let (waiter_store, waiter_hook) = (store.clone(), hook.clone());
        let waiter = std::thread::spawn(move || {
            let mut http = AnnouncingHttp(arrived_sender);
            ask(&waiter_store, &mut http, 1_000, false, &waiter_hook)
        });
        arrived_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("T2's refresh reached the network on its own flight — keyed by owner only, it would still be waiting on T1's");
        let answer = waiter.join().unwrap();
        assert_eq!(answer.as_deref(), Ok("access-t2"));
        // Let the leader finish; the flight map is clean afterwards.
        let _ = go_sender.send(());
        let _ = leader.join().unwrap();
    }

    /// (c): the rejection of one credential ends the session EXACTLY ONCE however many waiters
    /// the flight had — the leader runs the hook, the waiters only answer SignedOut.
    #[test]
    fn one_rejection_ends_the_session_exactly_once() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = Arc::new(MemoryStore::with(account(0, 0)));
        // The server holds NO live token: the refresh is rejected.
        let server = FakeServer::new(&[]);
        let hook = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(3));
        // The hook emulates the machine's real one: it CLEARS the matching credential, which is
        // what makes exactly-once deterministic in production — a thread that missed the flight
        // re-reads the cleared store and answers SignedOut without a refresh at all.
        let askers: Vec<_> = (0..3)
            .map(|_| {
                let (store, server, hook, start) =
                    (store.clone(), server.clone(), hook.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    let hook_store = store.clone();
                    let hook_count = hook.clone();
                    access_token_in(
                        &*store,
                        &mut FakeHttp(server),
                        1_000,
                        false,
                        &test_owner(),
                        crate::session_epoch::current(),
                        &move |_, _, _| {
                            hook_count.fetch_add(1, Ordering::SeqCst);
                            hook_store.clear();
                        },
                        None,
                    )
                    .map(|(token, _credential)| token)
                })
            })
            .collect();
        for asker in askers {
            assert_eq!(asker.join().unwrap(), Err(TokenError::SignedOut));
        }
        assert_eq!(
            hook.load(Ordering::SeqCst),
            1,
            "one credential, one rejection, one session-ending — never one per waiter"
        );
    }

    /// (c): a network error is every waiter's own answer, and signs nobody out.
    #[test]
    fn a_network_error_is_every_waiters_answer_and_signs_nobody_out() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = Arc::new(MemoryStore::with(account(0, 0)));
        let hook = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(2));
        let askers: Vec<_> = (0..2)
            .map(|_| {
                let (store, hook, start) = (store.clone(), hook.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    ask(&store, &mut Unreachable(0), 1_000, false, &hook)
                })
            })
            .collect();
        for asker in askers {
            match asker.join().unwrap() {
                Err(TokenError::Offline(_)) => {}
                other => panic!("a network error answers Offline, not {other:?}"),
            }
        }
        assert_eq!(
            hook.load(Ordering::SeqCst),
            0,
            "a network error never ends a session"
        );
        assert!(
            store.current().is_some(),
            "and nothing of the sign-in is cleared"
        );
    }

    /// (d): a leader that panics wakes its waiters with an error and clears the flight — nothing
    /// waits forever. The leader parks inside its network call until the waiter is queued on the
    /// flight, then panics; the guard's Drop publishes the failure.
    #[test]
    fn a_panicking_leader_wakes_its_waiters_with_an_error() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        struct PanicHttp {
            inside: std::sync::mpsc::Sender<()>,
            go: std::sync::mpsc::Receiver<()>,
        }
        impl Http for PanicHttp {
            fn exchange(&mut self, _request: &HttpRequest) -> Result<HttpResponse, CloudError> {
                let _ = self.inside.send(());
                let _ = self.go.recv();
                panic!("the leader dies inside its network call");
            }
        }
        let store = Arc::new(MemoryStore::with(account(0, 0)));
        let hook = Arc::new(AtomicUsize::new(0));
        let (inside_sender, inside_receiver) = std::sync::mpsc::channel();
        let (go_sender, go_receiver) = std::sync::mpsc::channel();
        let (leader_store, leader_hook) = (store.clone(), hook.clone());
        let leader = std::thread::spawn(move || {
            let mut http = PanicHttp {
                inside: inside_sender,
                go: go_receiver,
            };
            ask(&leader_store, &mut http, 1_000, false, &leader_hook)
        });
        // Wait until the leader is inside its network call, so the waiter surely joins the
        // flight instead of leading its own.
        inside_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the leader reached the network");
        let (waiter_store, waiter_hook) = (store.clone(), hook.clone());
        let waiter = std::thread::spawn(move || {
            ask(
                &waiter_store,
                &mut Unreachable(0),
                1_000,
                false,
                &waiter_hook,
            )
        });
        // Let the leader die now.
        let _ = go_sender.send(());
        assert!(leader.join().is_err(), "the leader panicked, as scripted");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(waiter.join().unwrap());
        });
        let answer = receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the waiter woke — a leader's panic never strands a flight");
        assert!(
            matches!(
                answer,
                Err(TokenError::Offline(_)) | Err(TokenError::Other(_))
            ),
            "the waiter woke with an error, not {answer:?}"
        );
        assert_eq!(hook.load(Ordering::SeqCst), 0, "nobody signed out");
        // The flight is cleared: the next ask leads its own.
        let hook2 = AtomicUsize::new(0);
        let answer = ask(&store, &mut Unreachable(0), 1_000, false, &hook2);
        assert!(matches!(answer, Err(TokenError::Offline(_))));
    }

    #[test]
    fn a_token_asked_for_another_owner_is_signed_out_and_requests_nothing() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        // I5 in the token layer: the stored sign-in is user-1's; a send of user-2's gets
        // SignedOut for that owner, no request, no clear, no hook.
        let store = MemoryStore::with(account(2_000, 500));
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let other = OwnerKey {
            origin: test_owner().origin.clone(),
            user_id: "user-2".into(),
        };
        let answer = access_token_in(
            &store,
            &mut FakeHttp(server.clone()),
            1_000,
            false,
            &other,
            crate::session_epoch::current(),
            &|_, _, _| {
                hook.fetch_add(1, Ordering::SeqCst);
            },
            None,
        );
        assert_eq!(answer, Err(TokenError::SignedOut));
        assert_eq!(server.requests(), 0);
        assert_eq!(hook.load(Ordering::SeqCst), 0);
        assert!(
            store.current().is_some(),
            "nothing of the stored sign-in is touched"
        );
    }

    /// AL4: the cheap epoch check and the account load are not atomic. A same-owner re-sign-in
    /// in that gap is caught by the epoch re-read under the account lock, so the old send never
    /// receives the new session's token. The positive control without the race answers the token.
    #[test]
    fn a_same_owner_re_sign_in_before_the_account_load_is_signed_out() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let store = Arc::new(MemoryStore::with(account(2_000, 500)));
        let epoch = crate::session_epoch::current();
        let resign = store.clone();
        BEFORE_ACCOUNT_LOAD_EPOCH_RECHECK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move || {
                let mut newer = account(2_000, 500);
                newer.access_token = "access-new-epoch".into();
                newer.refresh_token = "refresh-new-epoch".into();
                resign.save(&newer).unwrap();
                crate::session_epoch::set(epoch + 1);
            }));
        });
        let server = FakeServer::new(&[]);
        let answer = access_token_in(
            store.as_ref(),
            &mut FakeHttp(server.clone()),
            1_000,
            false,
            &test_owner(),
            epoch,
            &|_, _, _| {},
            None,
        );
        assert_eq!(answer.map(|pair| pair.0), Err(TokenError::SignedOut));
        assert_eq!(server.requests(), 0, "the stale send refreshed or fetched");

        // Positive control: with no same-owner re-sign-in in the gap, the detector can return a token.
        crate::session_epoch::set(epoch);
        let store = MemoryStore::with(account(2_000, 500));
        let answer = access_token_in(
            &store,
            &mut FakeHttp(server),
            1_000,
            false,
            &test_owner(),
            epoch,
            &|_, _, _| {},
            None,
        );
        assert_eq!(answer.map(|pair| pair.0).as_deref(), Ok("access-0"));
    }

    /// F1 through the production wiring: AccountTokens carries the SEND_CONTEXT epoch onto its
    /// blocking thread. A same-owner re-sign-in in the load gap moves the process epoch, and the
    /// old context must answer SignedOut rather than the new session's token. The positive control
    /// then shows the real token path answers when the epoch still matches.
    /// C5, the discriminating proof: the epoch is re-checked INSIDE the device-key lock. The
    /// test holds the lock, starts the forget on another thread (which blocks on the lock),
    /// moves the epoch, then releases: the forget must NOT run. With the bare pair — the check
    /// outside the lock — the worker's check passes before it ever blocks, the epoch move
    /// lands too late, and the forget runs: the test fails.
    #[tokio::test(flavor = "current_thread")]
    async fn the_forget_rechecks_the_epoch_inside_the_device_key_lock() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let owner = test_owner();
        let epoch = crate::session_epoch::current() + 5;
        crate::session_epoch::set(epoch);
        use bir_submit::TokenSource;
        let started = std::sync::Arc::new(std::sync::Barrier::new(2));
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // hold the device-key lock first: the worker's forget must queue behind it
        let worker = {
            let started = started.clone();
            let ran = ran.clone();
            let owner = owner.clone();
            std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                runtime.block_on(async {
                    SEND_CONTEXT
                        .scope(SendContext::new(owner, epoch), async {
                            started.wait();
                            AccountTokens.forget_device_key_if_current(&|| {
                                ran.store(true, std::sync::atomic::Ordering::SeqCst);
                            });
                        })
                        .await;
                });
            })
        };
        crate::relay::with_device_key_lock(|| {
            started.wait();
            // the worker is inside its call now, blocked on this lock. The epoch moves — the
            // newer session's sign-in — before the lock is released.
            std::thread::sleep(std::time::Duration::from_millis(200));
            crate::session_epoch::set(epoch + 1);
        });
        worker.join().unwrap();
        assert!(
            !ran.load(std::sync::atomic::Ordering::SeqCst),
            "the epoch moved while the forget waited on the lock: it must not run"
        );
        // positive control: with the epoch unmoved the same call forgets
        crate::session_epoch::set(epoch);
        let control_ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let control = control_ran.clone();
        SEND_CONTEXT
            .scope(SendContext::new(owner, epoch), async {
                AccountTokens.forget_device_key_if_current(&move || {
                    control.store(true, std::sync::atomic::Ordering::SeqCst);
                });
            })
            .await;
        assert!(
            control_ran.load(std::sync::atomic::Ordering::SeqCst),
            "positive control: an unmoved epoch forgets"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn account_tokens_carries_the_context_epoch_onto_the_blocking_thread() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("buwiz-cloud-account.json");
        crate::test_env::async_with_vars_scoped(
            [(
                crate::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            )],
            async {
                let mut stored = account(0, 0);
                stored.access_expires_at_unix = crate::cloud_account::unix_now() + 3600;
                save_stored(&stored).unwrap();
                let owner = OwnerKey::of(&stored).unwrap();
                let epoch = crate::session_epoch::current() + 7;
                crate::session_epoch::set(epoch);
                BEFORE_ACCOUNT_BLOCKING_WORK
                    .lock()
                    .unwrap()
                    .replace(Box::new(move || {
                        // Between the cheap pre-check and the blocking closure: only the fixed
                        // epoch's re-read under the account lock can catch this same-owner bump.
                        crate::session_epoch::set(epoch + 1);
                    }));
                let context = SendContext::new(owner.clone(), epoch);
                use bir_submit::TokenSource;
                let answer = SEND_CONTEXT
                    .scope(context.clone(), async {
                        AccountTokens.access_token(false).await
                    })
                    .await;
                assert!(
                    matches!(answer, Err(bir_submit::ClientError::SignedOut)),
                    "the old epoch received the new session's token: {answer:?}"
                );
                assert!(
                    context.credential().is_none(),
                    "the refused fetch recorded a credential"
                );

                // Positive control: the same production wiring answers the valid token when the
                // context epoch is the live epoch.
                crate::session_epoch::set(epoch + 1);
                let context = SendContext::new(owner, epoch + 1);
                let answer = SEND_CONTEXT
                    .scope(context, async { AccountTokens.access_token(false).await })
                    .await;
                assert_eq!(answer.unwrap(), "access-0");
            },
        )
        .await;
    }

    /// The cheap AccountTokens epoch pre-check itself: a context already stale before the ask
    /// never starts blocking account work. The fresh control enters it.
    #[tokio::test(flavor = "current_thread")]
    async fn account_tokens_stale_context_never_starts_account_work() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let owner = test_owner();
        let epoch = crate::session_epoch::current() + 3;
        crate::session_epoch::set(epoch + 1);
        let before = account_blocking_entrances();
        use bir_submit::TokenSource;
        let answer = SEND_CONTEXT
            .scope(SendContext::new(owner.clone(), epoch), async {
                AccountTokens.access_token(false).await
            })
            .await;
        assert!(matches!(answer, Err(bir_submit::ClientError::SignedOut)));
        assert_eq!(account_blocking_entrances(), before);

        crate::session_epoch::set(epoch + 2);
        let _answer = SEND_CONTEXT
            .scope(SendContext::new(owner, epoch + 2), async {
                AccountTokens.access_token(false).await
            })
            .await;
        assert_eq!(account_blocking_entrances(), before + 1);
    }

    /// The real AccountTokens implementation, not a fake: device-key deletion belongs only to
    /// the send context's epoch.
    #[tokio::test(flavor = "current_thread")]
    async fn account_tokens_device_key_is_current_only_in_the_context_epoch() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let owner = test_owner();
        let epoch = crate::session_epoch::current() + 5;
        crate::session_epoch::set(epoch);
        use bir_submit::TokenSource;
        SEND_CONTEXT
            .scope(SendContext::new(owner.clone(), epoch), async {
                assert!(AccountTokens.device_key_is_current());
            })
            .await;
        crate::session_epoch::set(epoch + 1);
        SEND_CONTEXT
            .scope(SendContext::new(owner, epoch), async {
                assert!(
                    !AccountTokens.device_key_is_current(),
                    "a stale send context still owns the device key"
                );
            })
            .await;
    }

    #[test]
    fn end_session_for_runs_every_registered_hook_and_clears_nothing_itself() {
        let _turn = turn();
        static FIRST: AtomicUsize = AtomicUsize::new(0);
        static SECOND: AtomicUsize = AtomicUsize::new(0);
        fn first(_: OwnerKey, _: u64, _: String) {
            FIRST.fetch_add(1, Ordering::SeqCst);
        }
        fn second(_: OwnerKey, _: u64, _: String) {
            SECOND.fetch_add(1, Ordering::SeqCst);
        }
        on_session_ended(first);
        on_session_ended(second);
        // §4: bir-core no longer clears anything itself — the registered hooks own the clear
        // and the close. Both run here: the GUI and the daemon are one test process.
        let store = MemoryStore::with(account(5_000, 500));
        end_session_for(test_owner(), 1, "refresh-token".to_string());
        assert_eq!(FIRST.load(Ordering::SeqCst), 1);
        assert_eq!(SECOND.load(Ordering::SeqCst), 1);
        assert!(store.current().is_some(), "nothing is cleared here");
    }
    /// #648: the shared harness for the compare-and-save race tests. `writer` runs one of
    /// the REAL production paths — the token rotation's own `access_token_in`, or the two
    /// profile merges — parked after its check and before its write, inside the locked
    /// section. The sign-out runs in its own thread: able to finish inside that gap, it
    /// removes the file and the write then brings the sign-in BACK (red); unable to, because
    /// the gap is inside the lock, it can only run after the save — and removes what the
    /// save wrote, so the sign-in never comes back.
    fn assert_sign_out_in_the_check_save_gap_never_resurrects(
        fixture: StoredAccount,
        writer: impl FnOnce() + Send + 'static,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (
                    crate::cloud_account::ENV_ACCOUNT_FILE,
                    Some(path.to_str().unwrap()),
                ),
            ],
            || {
                save_stored(&fixture).unwrap();
                let _pause_reset = crate::cloud_account::RenamePauseReset;
                let parked = std::sync::Arc::new(std::sync::Barrier::new(2));
                let release = std::sync::Arc::new(std::sync::Barrier::new(2));
                *crate::cloud_account::CHECK_SAVE_PAUSE_FOR_TEST
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some((path.clone(), parked.clone(), release.clone()));
                let writer = std::thread::spawn(writer);
                parked.wait();
                let sign_out_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let done_in_thread = sign_out_done.clone();
                let sign_out = std::thread::spawn(move || {
                    let forgotten = crate::cloud_account::forget_stored_account();
                    done_in_thread.store(true, std::sync::atomic::Ordering::SeqCst);
                    forgotten
                });
                std::thread::sleep(std::time::Duration::from_millis(300));
                assert!(
                    !sign_out_done.load(std::sync::atomic::Ordering::SeqCst),
                    "the sign-out finished inside the check-to-save gap — the write that                      follows overwrites it back into existence"
                );
                release.wait();
                writer.join().unwrap();
                let forgotten = sign_out.join().unwrap();
                assert!(forgotten.is_ok(), "the sign-out completes: {forgotten:?}");
                assert!(
                    !path.exists(),
                    "the sign-in file is back after the sign-out: the write resurrected it"
                );
            },
        );
    }

    /// #648: the REAL rotation path — `access_token_in` against the production SavedAccount
    /// store, with the pause inside its compare-and-save. A sign-out landing between the
    /// rotation's check and its save stays signed out.
    #[test]
    fn a_rotation_save_racing_a_sign_out_stays_signed_out() {
        let _epoch_turn = crate::session_epoch::test_turn();
        assert_sign_out_in_the_check_save_gap_never_resurrects(account(0, 0), || {
            let store = SavedAccount;
            let server = FakeServer::new(&["refresh-0"]);
            let mut http = FakeHttp(server);
            let hook = AtomicUsize::new(0);
            let answer = access_token_in(
                &store,
                &mut http,
                1_000,
                true,
                &test_owner(),
                crate::session_epoch::current(),
                &|_, _, _| {
                    hook.fetch_add(1, Ordering::SeqCst);
                },
                None,
            );
            assert!(answer.is_ok(), "the rotation answers: {answer:?}");
        });
    }

    /// Freshness is exact owner-scoped `/me` proof: missing, future or old timestamps fail closed;
    /// no-evidence ordinary accounts stay on main's path even when that proof is absent.
    fn pre_send_case(
        server_practice: bool,
        omit_practice: bool,
        wrong_user: bool,
        stop_server: bool,
        confirmed_at_unix: i64,
    ) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (
                    crate::cloud_account::ENV_ACCOUNT_FILE,
                    Some(path.to_str().unwrap()),
                ),
            ],
            || {
                let runtime = tokio::runtime::Runtime::new().unwrap();
                let options = crate::mock_account::MockOptions {
                    auto_approve: true,
                    practice: if server_practice {
                        vec!["dev@buwiz.local".to_string()]
                    } else {
                        Vec::new()
                    },
                    omit_practice,
                    ..crate::mock_account::MockOptions::default()
                };
                let mock = runtime
                    .block_on(crate::mock_account::MockAccount::start_with(
                        "127.0.0.1:0".parse().unwrap(),
                        options,
                    ))
                    .unwrap();
                let mut http = crate::cloud_account::BlockingHttp::new();
                let challenge = crate::cloud_account::start_device(
                    &mut http,
                    &mock.url(),
                    crate::cloud_account::unix_now(),
                    "pre-send-confirmation-test",
                )
                .unwrap();
                let tokens = crate::cloud_account::poll_until(
                    &mut http,
                    &challenge,
                    &mut crate::cloud_account::unix_now,
                    &mut |_| {},
                )
                .unwrap();
                let (user_id, email, _) = crate::cloud_account::load_profile(
                    &mut http,
                    &mock.url(),
                    &tokens.access_token,
                )
                .unwrap();
                let stored = crate::cloud_account::StoredAccount {
                    server_url: mock.url(),
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at_unix: crate::cloud_account::unix_now() + 900,
                    user_id: if wrong_user {
                        "someone-else".to_string()
                    } else {
                        user_id
                    },
                    email,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: confirmed_at_unix,
                    practice: false,
                };
                save_stored(&stored).unwrap();
                let owner = OwnerKey::of(&stored).unwrap();
                if stop_server {
                    drop(mock);
                }
                let practice_before = crate::transport::practice_account();
                let confirmed = confirm_not_practice_for_send(&owner);
                crate::transport::set_practice_account(practice_before);
                confirmed
            },
        )
    }

    /// The send path's pre-transport account proof: ordinary refreshes; failure, practice,
    /// and another user refuse. The final row is the clock attack: a timestamp that looks
    /// fresh never skips `/me`, and the server's current practice answer wins.
    #[test]
    fn pre_send_confirmation_rows() {
        let now = crate::cloud_account::unix_now();
        assert!(pre_send_case(false, false, false, false, now - 3600));
        assert!(!pre_send_case(false, false, false, true, now - 3600));
        assert!(!pre_send_case(true, false, false, false, now - 3600));
        assert!(!pre_send_case(false, false, true, false, now - 3600));
        assert!(!pre_send_case(true, false, false, false, now));
        assert!(
            !pre_send_case(false, true, false, false, now - 3600),
            "a missing practice answer proved not-practice"
        );
    }

    #[test]
    fn practice_freshness_and_decision_rows() {
        let now = 1_000;
        let owner = test_owner();
        let mut stored = account(0, 0);
        stored.practice = false;
        assert!(
            !fresh_not_practice(&stored, &owner, now),
            "missing is fresh"
        );
        stored.practice_confirmed_at_unix = now;
        assert!(
            fresh_not_practice(&stored, &owner, now),
            "just-confirmed is not fresh"
        );
        stored.practice_confirmed_at_unix = now + 1;
        assert!(!fresh_not_practice(&stored, &owner, now), "future is fresh");
        stored.practice_confirmed_at_unix = now - PRACTICE_CONFIRMED_FRESH_SECONDS - 1;
        assert!(!fresh_not_practice(&stored, &owner, now), "old is fresh");
        stored.practice_confirmed_at_unix = now;
        let mut other_account = stored.clone();
        other_account.user_id = "user-2".into();
        let other_owner = OwnerKey::of(&other_account).unwrap();
        assert!(
            !fresh_not_practice(&stored, &other_owner, now),
            "A decided for B"
        );

        assert_eq!(
            practice_decision(false, Some(&stored), Some(&owner), now),
            (false, false)
        );
        assert_eq!(
            practice_decision(true, Some(&stored), Some(&owner), now),
            (false, true)
        );
        stored.practice_confirmed_at_unix = 0;
        assert_eq!(
            practice_decision(true, Some(&stored), Some(&owner), now),
            (true, true)
        );
        assert_eq!(
            practice_decision(false, Some(&stored), Some(&owner), now),
            (false, false)
        );
        stored.practice = true;
        assert_eq!(
            practice_decision(false, Some(&stored), Some(&owner), now),
            (true, true)
        );
    }

    /// Token rotation preserves credentials and timestamps; it is not `/me` proof and never
    /// renews practice freshness by itself.
    #[test]
    fn token_rotation_never_renews_practice_freshness() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let _turn = turn();
        let mut initial = account(0, 0);
        initial.practice_confirmed_at_unix = 111;
        let store = MemoryStore::with(initial);
        let server = FakeServer::new(&["refresh-0"]);
        let hook = AtomicUsize::new(0);
        let mut http = FakeHttp(server);
        assert!(ask(&store, &mut http, 1_000, true, &hook).is_ok());
        assert_eq!(
            store.current().unwrap().practice_confirmed_at_unix,
            111,
            "token rotation rewrote the `/me` confirmation timestamp"
        );
    }

    /// The offline merge keeps the account reachable offline but does not renew the server
    /// confirmation timestamp: `None` preserves exactly what was already stored.
    #[test]
    fn offline_merge_never_renews_practice_freshness() {
        let _turn = turn();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (
                    crate::cloud_account::ENV_ACCOUNT_FILE,
                    Some(path.to_str().unwrap()),
                ),
            ],
            || {
                let mut stored = account(0, 0);
                stored.practice_confirmed_at_unix = 111;
                save_stored(&stored).unwrap();
                let owner = test_owner();
                assert!(
                    merge_profile_if(
                        &owner,
                        &stored.refresh_token,
                        &stored.user_id,
                        stored.email.clone(),
                        stored.practice,
                        true,
                        None,
                    )
                    .unwrap()
                );
                assert_eq!(
                    cloud_account::load_stored_account()
                        .unwrap()
                        .unwrap()
                        .practice_confirmed_at_unix,
                    111,
                    "an offline merge renewed `/me` freshness"
                );
            },
        );
    }

    /// #648: the REAL merge_profile_if path.
    #[test]
    fn a_profile_merge_if_racing_a_sign_out_stays_signed_out() {
        assert_sign_out_in_the_check_save_gap_never_resurrects(account(0, 0), || {
            let merged = merge_profile_if(
                &test_owner(),
                "refresh-0",
                "user-1",
                Some("newer@example.test".into()),
                true,
                false,
                Some(1),
            )
            .unwrap();
            assert!(merged, "the merge writes while the sign-in stands");
        });
    }

    /// #648: the REAL merge_profile_for_owner path.
    #[test]
    fn a_profile_merge_for_owner_racing_a_sign_out_stays_signed_out() {
        assert_sign_out_in_the_check_save_gap_never_resurrects(account(0, 0), || {
            let merged = merge_profile_for_owner(
                &test_owner(),
                "refresh-0",
                "user-1",
                Some("newer@example.test".into()),
                true,
                false,
                Some(1),
            )
            .unwrap();
            assert!(merged, "the merge writes while the sign-in stands");
        });
    }
}
