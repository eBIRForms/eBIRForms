//! The account confirmation feed's read rule and synchronization state machine.

use crate::confirmations::{ConfirmationMatchReport, match_account_confirmations};
use crate::db::{Database, DbError};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

mod mail;
pub(crate) use mail::mail_check_due;
pub use mail::want_mail_check;

/// Why the feed is being read. Only the scheduled read is conditional on a
/// waiting feed-path return; sign-in/app-start and a person's Check Now are explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountConfirmationSyncCause {
    /// App start and sign-in. Mail's boxes are asked for first.
    Open,
    Scheduled,
    Manual,
    /// Mail is opened, or its turn has come. Nothing is read while the server
    /// has it switched off, or when nothing is new.
    Mail,
}

/// The result of one feed check. Error text is for display after the host masks
/// it; tokens and account keys never enter it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountConfirmationSyncOutcome {
    SignedOut,
    /// Nothing to read: no return waits, or Mail is off or was just checked.
    NoWaitingReturn,
    NoConfirmationAddress,
    RateLimited {
        retry_after_unix: Option<i64>,
    },
    Failed(String),
    /// The page cap ended this check with a walk still in progress. It is not
    /// a failure: the next check resumes the stored cursor.
    Partial {
        pages: usize,
        items: usize,
        skipped: usize,
        matches: ConfirmationMatchReport,
    },
    Synced {
        pages: usize,
        items: usize,
        skipped: usize,
        matches: ConfirmationMatchReport,
    },
}

pub(crate) type FeedPageFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<bir_submit::BirConfirmationPage, bir_submit::ClientError>>
            + Send
            + 'a,
    >,
>;
pub(crate) type TinsFuture<'a> =
    Pin<Box<dyn Future<Output = bir_submit::tins::TinsRead> + Send + 'a>>;
pub(crate) type MailFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, bir_submit::ClientError>> + Send + 'a>>;

/// The small slice of the account client the feed walk uses, so the read rule
/// is tested without a network. What it does not say of Mail is what a server
/// from before Mail says.
pub(crate) trait ConfirmationFeedReader: Send + Sync {
    fn account_tins<'a>(&'a self) -> TinsFuture<'a>;
    fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a>;

    /// The letters of one of the account's rows alone.
    fn row_page<'a>(&'a self, _row: &'a str, _cursor: Option<&'a str>) -> FeedPageFuture<'a> {
        Box::pin(async {
            Ok(bir_submit::BirConfirmationPage {
                confirmations: Vec::new(),
                next_cursor: None,
                skipped: 0,
            })
        })
    }

    fn mail_boxes(&self) -> MailFuture<'_, Option<bir_submit::MailBoxes>> {
        Box::pin(async { Ok(None) })
    }

    fn mark_mail_read<'a>(&'a self, _ids: &'a [String]) -> MailFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

impl ConfirmationFeedReader for bir_submit::Submitter {
    fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
        Box::pin(async move { self.account_tins(60).await })
    }

    fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
        Box::pin(async move { self.bir_confirmations(cursor, None).await })
    }

    fn row_page<'a>(&'a self, row: &'a str, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
        Box::pin(async move { self.bir_confirmations(cursor, Some(row)).await })
    }

    fn mail_boxes(&self) -> MailFuture<'_, Option<bir_submit::MailBoxes>> {
        Box::pin(self.mail_boxes())
    }

    fn mark_mail_read<'a>(&'a self, ids: &'a [String]) -> MailFuture<'a, ()> {
        Box::pin(self.mark_mail_read(ids))
    }
}

/// The sign-in facts a feed read must keep belonging to. Network answers that
/// arrive after sign-out or another sign-in are never written into the old room.
#[derive(Clone)]
pub(crate) struct AccountConfirmationSessionBinding {
    owner: Option<crate::account_session::OwnerKey>,
    epoch: u64,
}

impl AccountConfirmationSessionBinding {
    fn current() -> Self {
        Self {
            owner: crate::account_session::stored_owner(),
            epoch: crate::session_epoch::current(),
        }
    }

    fn valid(&self) -> bool {
        let (cached_owner, _) = crate::account_session::cache_owner_with_generation();
        cached_owner == self.owner && crate::session_epoch::current() == self.epoch
    }
}

static FEED_SYNC_FLIGHT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// One feed check reads at most this many pages. A longer first walk keeps its
/// cursor and continues on the next check instead of monopolizing the room.
const CONFIRMATION_FEED_PAGE_LIMIT: usize = 50;
/// Consecutive failures of one stored cursor before its interrupted walk is
/// forgotten. A rate limit is a wait, never a cursor failure.
const CONFIRMATION_FEED_CURSOR_FAILURE_LIMIT: u32 = 3;
/// Reads of one page whose unreadable items hold the walk before they are
/// counted, skipped, and left behind. The count is durable because every try
/// is its own check.
const CONFIRMATION_FEED_UNREADABLE_PAGE_ATTEMPT_LIMIT: u32 = 3;

fn forget_interrupted_walk(state: &mut crate::db::AccountConfirmationFeedState) {
    state.walk_in_progress = false;
    state.walk_cursor = None;
    state.walk_floor_stored_at = None;
    state.walk_max_stored_at = None;
    state.walk_seen_cursors = Vec::new();
    state.walk_cursor_failures = 0;
    state.walk_unreadable_attempts = 0;
}

fn lock_database(
    db: &Arc<Mutex<Database>>,
) -> Result<std::sync::MutexGuard<'_, Database>, DbError> {
    db.lock()
        .map_err(|_| DbError::Other("database lock poisoned".into()))
}

fn rate_limit_retry_after(error: &bir_submit::ClientError, now: i64) -> Option<Option<i64>> {
    match error {
        bir_submit::ClientError::NotATry {
            status: 429,
            wait_until,
            ..
        } => Some(Some(
            wait_until.map(|time| time.timestamp()).unwrap_or(now + 60),
        )),
        bir_submit::ClientError::Server {
            status: 429,
            retry_after,
            ..
        } => Some(Some(
            retry_after.map(|time| time.timestamp()).unwrap_or(now + 60),
        )),
        _ => None,
    }
}

fn bad_cursor(error: &bir_submit::ClientError) -> bool {
    matches!(
        error,
        bir_submit::ClientError::Server { status: 400, code, .. } if code == "bad_request"
    )
}

fn feed_error_text(error: &bir_submit::ClientError) -> String {
    crate::logging::redact_external_text_for_log(&error.to_string())
}

/// Read the account's feed as the signed-in account on the configured server.
pub async fn sync_account_confirmations(
    db: Arc<Mutex<Database>>,
    cause: AccountConfirmationSyncCause,
) -> AccountConfirmationSyncOutcome {
    sync_account_confirmations_inner(db, cause, None).await
}

/// Read the feed for exactly the room tick's owner and session epoch. A worker
/// passes these rather than letting a sign-in that lands in between choose them.
pub async fn sync_account_confirmations_for(
    db: Arc<Mutex<Database>>,
    cause: AccountConfirmationSyncCause,
    owner: crate::account_session::OwnerKey,
    epoch: u64,
) -> AccountConfirmationSyncOutcome {
    sync_account_confirmations_inner(db, cause, Some((owner, epoch))).await
}

async fn sync_account_confirmations_inner(
    db: Arc<Mutex<Database>>,
    cause: AccountConfirmationSyncCause,
    bound_session: Option<(crate::account_session::OwnerKey, u64)>,
) -> AccountConfirmationSyncOutcome {
    let session = bound_session
        .map(|(owner, epoch)| AccountConfirmationSessionBinding {
            owner: Some(owner),
            epoch,
        })
        .unwrap_or_else(AccountConfirmationSessionBinding::current);
    let Ok(Some(stored)) = crate::cloud_account::load_stored_account() else {
        return AccountConfirmationSyncOutcome::SignedOut;
    };
    if !session.valid() {
        return AccountConfirmationSyncOutcome::SignedOut;
    }
    let server = match crate::cloud_account::configured_server() {
        Ok(server) => server,
        Err(error) => return AccountConfirmationSyncOutcome::Failed(error.to_string()),
    };
    let submitter = match crate::relay::account_submitter() {
        Ok(submitter) => submitter,
        Err(error) => {
            return AccountConfirmationSyncOutcome::Failed(
                crate::logging::redact_external_text_for_log(&error.to_string()),
            );
        }
    };
    let Some(owner) = crate::account_session::OwnerKey::of(&stored) else {
        return AccountConfirmationSyncOutcome::Failed(
            "the stored account's server address could not be read".into(),
        );
    };
    if session
        .owner
        .as_ref()
        .is_some_and(|expected| *expected != owner)
    {
        return AccountConfirmationSyncOutcome::SignedOut;
    }
    let context = crate::account_session::SendContext::new(owner, session.epoch);
    crate::account_session::SEND_CONTEXT
        .scope(context, async {
            sync_account_confirmations_with(
                submitter.as_ref(),
                &server.url,
                &stored.user_id,
                db,
                cause,
                Some(session),
            )
            .await
        })
        .await
}

pub(crate) async fn sync_account_confirmations_with(
    reader: &dyn ConfirmationFeedReader,
    server_url: &str,
    account_key: &str,
    db: Arc<Mutex<Database>>,
    cause: AccountConfirmationSyncCause,
    session: Option<AccountConfirmationSessionBinding>,
) -> AccountConfirmationSyncOutcome {
    let _flight = FEED_SYNC_FLIGHT.lock().await;
    let check = mail::Check {
        reader,
        server_url,
        account_key,
        db: &db,
        session: session.as_ref(),
    };
    match cause {
        AccountConfirmationSyncCause::Open | AccountConfirmationSyncCause::Mail => {
            check.run(cause).await
        }
        AccountConfirmationSyncCause::Scheduled | AccountConfirmationSyncCause::Manual => {
            read_feed(
                reader,
                server_url,
                account_key,
                &db,
                cause,
                session.as_ref(),
            )
            .await
        }
    }
}

/// Walk the feed from its newest letter to the ones that are here, then match
/// what is here with this device's sends. The caller holds the flight.
async fn read_feed(
    reader: &dyn ConfirmationFeedReader,
    server_url: &str,
    account_key: &str,
    db: &Arc<Mutex<Database>>,
    cause: AccountConfirmationSyncCause,
    session: Option<&AccountConfirmationSessionBinding>,
) -> AccountConfirmationSyncOutcome {
    let now = chrono::Utc::now();

    let (waiting, stored_state, mail_on) = match lock_database(db).and_then(|guard| {
        Ok((
            !guard.returns_awaiting_account_confirmation(now)?.is_empty(),
            guard.account_confirmation_feed_state(server_url, account_key)?,
            guard.account_mail(server_url, account_key)?.on,
        ))
    }) {
        Ok(read) => read,
        Err(error) => return AccountConfirmationSyncOutcome::Failed(error.to_string()),
    };
    let resuming = stored_state
        .as_ref()
        .is_some_and(|state| state.walk_in_progress);
    if cause == AccountConfirmationSyncCause::Scheduled && !waiting && !resuming {
        return AccountConfirmationSyncOutcome::NoWaitingReturn;
    }

    let mut state = stored_state
        .unwrap_or_else(|| crate::db::AccountConfirmationFeedState::new(server_url, account_key));
    let now_unix = now.timestamp();
    if state.retry_after_unix.is_some_and(|retry| retry > now_unix) {
        return AccountConfirmationSyncOutcome::RateLimited {
            retry_after_unix: state.retry_after_unix,
        };
    }

    // Mail asked for its boxes just now: whose mail this account reads is known.
    if cause != AccountConfirmationSyncCause::Mail {
        let tins = match reader.account_tins().await {
            Ok(tins) => tins,
            Err(error) => return AccountConfirmationSyncOutcome::Failed(error.to_string()),
        };
        if session.is_some_and(|binding| !binding.valid()) {
            return AccountConfirmationSyncOutcome::SignedOut;
        }
        if let Err(error) = lock_database(db)
            .and_then(|guard| guard.resolve_unknown_confirmation_owner_flags(&tins))
        {
            return AccountConfirmationSyncOutcome::Failed(error.to_string());
        }
        let has_address = tins.rows.iter().any(|row| {
            row.confirmation_email
                .as_deref()
                .is_some_and(|email| !email.trim().is_empty())
        });
        if !has_address && !mail_on {
            if state.walk_in_progress {
                forget_interrupted_walk(&mut state);
                if let Err(error) = lock_database(db)
                    .and_then(|guard| guard.save_account_confirmation_feed_state(&state))
                {
                    return AccountConfirmationSyncOutcome::Failed(error.to_string());
                }
            }
            return AccountConfirmationSyncOutcome::NoConfirmationAddress;
        }
    }

    let completed_newest = state.newest_stored_at;
    let (mut cursor, floor, mut walk_max) = if state.walk_in_progress {
        (
            state.walk_cursor.clone(),
            state.walk_floor_stored_at,
            state.walk_max_stored_at,
        )
    } else {
        (
            None,
            state.newest_stored_at.map(|newest| newest - 600),
            None,
        )
    };
    let previous_completed_at = state.last_completed_at.clone();
    let mut pages = 0usize;
    let mut items = 0usize;
    let mut skipped = 0usize;
    let mut completed = false;
    let mut partial = false;
    let mut rate_limit: Option<Option<i64>> = None;
    let mut failure: Option<String> = None;
    let mut seen_cursor_list = state.walk_seen_cursors.clone();
    let mut seen_cursors: std::collections::HashSet<String> =
        seen_cursor_list.iter().cloned().collect();
    if let Some(cursor) = cursor.clone()
        && seen_cursors.insert(cursor.clone())
    {
        seen_cursor_list.push(cursor);
    }

    loop {
        match reader.confirmations_page(cursor.as_deref()).await {
            Ok(page) => {
                if session.is_some_and(|binding| !binding.valid()) {
                    failure = Some("the account session changed during the feed read".into());
                    break;
                }
                pages += 1;
                items += page.confirmations.len();
                skipped += page.skipped;
                for item in &page.confirmations {
                    walk_max = Some(
                        walk_max.map_or(item.stored_at, |known: i64| known.max(item.stored_at)),
                    );
                }
                let reached_floor = floor.is_some_and(|floor| {
                    page.confirmations.iter().any(|item| item.stored_at < floor)
                });
                let next = page.next_cursor.clone();
                let repeated_cursor = next
                    .as_ref()
                    .is_some_and(|next| seen_cursors.contains(next));
                let unreadable_attempts = if page.skipped > 0 {
                    state.walk_unreadable_attempts + 1
                } else {
                    0
                };
                let unreadable_retry_exhausted = page.skipped > 0
                    && unreadable_attempts >= CONFIRMATION_FEED_UNREADABLE_PAGE_ATTEMPT_LIMIT;
                let blocked_by_unreadable = page.skipped > 0 && !unreadable_retry_exhausted;
                // A cursor the walk never follows while it holds this page is
                // not "seen" yet. Recording it here made the recovered retry
                // of the same page look like a server cursor cycle.
                if !blocked_by_unreadable
                    && let Some(next) = &next
                    && seen_cursors.insert(next.clone())
                {
                    seen_cursor_list.push(next.clone());
                }
                let finished_walk = !blocked_by_unreadable && (next.is_none() || reached_floor);
                let hit_page_cap = !finished_walk
                    && !blocked_by_unreadable
                    && !repeated_cursor
                    && pages >= CONFIRMATION_FEED_PAGE_LIMIT;
                let clear_walk = !blocked_by_unreadable && (finished_walk || repeated_cursor);
                let newest_stored_at = if finished_walk {
                    match (completed_newest, walk_max) {
                        (Some(old), Some(seen)) => Some(old.max(seen)),
                        (Some(old), None) => Some(old),
                        (None, seen) => seen,
                    }
                } else {
                    completed_newest
                };
                state = crate::db::AccountConfirmationFeedState {
                    server_url: server_url.to_owned(),
                    account_key: account_key.to_owned(),
                    newest_stored_at,
                    last_completed_at: if finished_walk {
                        Some(chrono::Utc::now().to_rfc3339())
                    } else {
                        previous_completed_at.clone()
                    },
                    walk_in_progress: !clear_walk,
                    walk_cursor: if clear_walk {
                        None
                    } else if blocked_by_unreadable {
                        cursor.clone()
                    } else {
                        next.clone()
                    },
                    walk_floor_stored_at: if repeated_cursor { None } else { floor },
                    walk_max_stored_at: if repeated_cursor { None } else { walk_max },
                    walk_seen_cursors: if clear_walk {
                        Vec::new()
                    } else {
                        seen_cursor_list.clone()
                    },
                    walk_cursor_failures: 0,
                    walk_unreadable_attempts: if blocked_by_unreadable {
                        unreadable_attempts
                    } else {
                        0
                    },
                    retry_after_unix: None,
                };
                let write = lock_database(db).and_then(|guard| {
                    guard.store_account_confirmation_page(&state, &page.confirmations)?;
                    if finished_walk {
                        guard.end_mail_walk(server_url, account_key)?;
                    }
                    Ok(())
                });
                if let Err(error) = write {
                    failure = Some(error.to_string());
                    break;
                }
                if blocked_by_unreadable {
                    partial = true;
                    break;
                }
                if finished_walk {
                    completed = true;
                    break;
                }
                if repeated_cursor {
                    failure = Some("the account server repeated a confirmation feed cursor".into());
                    break;
                }
                if hit_page_cap {
                    partial = true;
                    break;
                }
                cursor = next;
            }
            Err(error) => {
                if session.is_some_and(|binding| !binding.valid()) {
                    failure = Some("the account session changed during the feed read".into());
                    break;
                }
                if let Some(retry) = rate_limit_retry_after(&error, now_unix) {
                    rate_limit = Some(retry);
                } else {
                    failure = Some(feed_error_text(&error));
                }
                let bad_cursor = bad_cursor(&error);
                let cursor_failures = if bad_cursor || rate_limit.is_some() || cursor.is_none() {
                    state.walk_cursor_failures
                } else {
                    state.walk_cursor_failures + 1
                };
                let forget_bad_cursor =
                    bad_cursor || cursor_failures >= CONFIRMATION_FEED_CURSOR_FAILURE_LIMIT;
                let resumable = !forget_bad_cursor && cursor.is_some();
                state = crate::db::AccountConfirmationFeedState {
                    server_url: server_url.to_owned(),
                    account_key: account_key.to_owned(),
                    newest_stored_at: completed_newest,
                    last_completed_at: state.last_completed_at.clone(),
                    walk_in_progress: resumable,
                    walk_cursor: if resumable { cursor.clone() } else { None },
                    walk_floor_stored_at: if resumable { floor } else { None },
                    walk_max_stored_at: if resumable { walk_max } else { None },
                    walk_seen_cursors: if resumable {
                        seen_cursor_list.clone()
                    } else {
                        Vec::new()
                    },
                    walk_cursor_failures: if resumable { cursor_failures } else { 0 },
                    walk_unreadable_attempts: if resumable || cursor.is_none() {
                        state.walk_unreadable_attempts
                    } else {
                        0
                    },
                    retry_after_unix: rate_limit.flatten(),
                };
                if let Err(write_error) = lock_database(db)
                    .and_then(|guard| guard.save_account_confirmation_feed_state(&state))
                {
                    failure = Some(write_error.to_string());
                    rate_limit = None;
                }
                break;
            }
        }
    }

    if partial && state.walk_in_progress {
        // A startup walk can begin because sign-in/app-start asked for it while
        // no return is waiting yet. Its continuation still needs the minute job,
        // or the stored cursor is never read again.
        if let Err(error) = lock_database(db).map(|guard| {
            crate::background_cron::schedule_account_confirmation_poll(&guard);
        }) {
            return AccountConfirmationSyncOutcome::Failed(error.to_string());
        }
    }

    if session.is_some_and(|binding| !binding.valid()) {
        return AccountConfirmationSyncOutcome::Failed(
            "the account session changed during the feed read".into(),
        );
    }

    let matches = match lock_database(db)
        .and_then(|guard| match_account_confirmations(&guard, server_url, account_key))
    {
        Ok(report) => report,
        Err(error) => {
            return AccountConfirmationSyncOutcome::Failed(error.to_string());
        }
    };

    if let Some(retry_after_unix) = rate_limit {
        return AccountConfirmationSyncOutcome::RateLimited { retry_after_unix };
    }
    if let Some(error) = failure {
        return AccountConfirmationSyncOutcome::Failed(error);
    }
    if completed {
        AccountConfirmationSyncOutcome::Synced {
            pages,
            items,
            skipped,
            matches,
        }
    } else if partial {
        AccountConfirmationSyncOutcome::Partial {
            pages,
            items,
            skipped,
            matches,
        }
    } else {
        AccountConfirmationSyncOutcome::Failed("the confirmation feed walk did not finish".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::AccountConfirmationFeedState;
    use std::collections::VecDeque;

    struct FakeFeed {
        tins: bir_submit::AccountTins,
        answers: Mutex<VecDeque<Result<bir_submit::BirConfirmationPage, bir_submit::ClientError>>>,
        calls: Mutex<Vec<Option<String>>>,
        tin_calls: Mutex<usize>,
    }

    pub(super) fn account_tins(with_address: bool) -> bir_submit::AccountTins {
        let confirmation_email = with_address
            .then(|| serde_json::Value::String("123456788@buwiz.com".into()))
            .unwrap_or(serde_json::Value::Null);
        bir_submit::AccountTins::parse(
            &serde_json::json!({
                "include": "all",
                "profiles": [{
                    "id": "profile-1",
                    "tin": "123456788",
                    "registered_name": "Fixture Corp",
                    "status": "approved",
                    "can_send": true,
                    "confirmation_email": confirmation_email,
                }]
            }),
            1,
        )
    }

    impl FakeFeed {
        fn new(
            with_address: bool,
            answers: Vec<Result<bir_submit::BirConfirmationPage, bir_submit::ClientError>>,
        ) -> Self {
            Self {
                tins: account_tins(with_address),
                answers: Mutex::new(answers.into()),
                calls: Mutex::new(Vec::new()),
                tin_calls: Mutex::new(0),
            }
        }
    }

    impl ConfirmationFeedReader for FakeFeed {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async move {
                *self.tin_calls.lock().expect("tin calls") += 1;
                Ok(self.tins.clone())
            })
        }

        fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .expect("calls")
                    .push(cursor.map(str::to_owned));
                self.answers
                    .lock()
                    .expect("answers")
                    .pop_front()
                    .unwrap_or_else(|| {
                        Ok(bir_submit::BirConfirmationPage {
                            confirmations: Vec::new(),
                            next_cursor: None,
                            skipped: 0,
                        })
                    })
            })
        }
    }

    struct RepeatingEmptyFeed {
        tins: bir_submit::AccountTins,
        calls: Mutex<Vec<Option<String>>>,
    }

    impl ConfirmationFeedReader for RepeatingEmptyFeed {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async move { Ok(self.tins.clone()) })
        }

        fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .expect("calls")
                    .push(cursor.map(str::to_owned));
                Ok(page(Vec::new(), Some(cursor.unwrap_or("cursor-one"))))
            })
        }
    }

    struct EpochChangingFeed {
        tins: bir_submit::AccountTins,
        epoch: u64,
        changed: Mutex<bool>,
        calls: Mutex<Vec<Option<String>>>,
    }

    impl ConfirmationFeedReader for EpochChangingFeed {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async move { Ok(self.tins.clone()) })
        }

        fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .expect("calls")
                    .push(cursor.map(str::to_owned));
                let mut changed = self.changed.lock().expect("changed");
                if !*changed {
                    crate::session_epoch::set(self.epoch + 1);
                    *changed = true;
                }
                Ok(page(vec![item("before-change", 100)], Some("cursor-one")))
            })
        }
    }

    struct FlakyTinsFeed {
        tins: bir_submit::AccountTins,
        fail_first: Mutex<bool>,
    }

    impl ConfirmationFeedReader for FlakyTinsFeed {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async move {
                let mut fail = self.fail_first.lock().expect("fail first");
                if *fail {
                    *fail = false;
                    Err(bir_submit::tins::TinsError::Offline)
                } else {
                    Ok(self.tins.clone())
                }
            })
        }

        fn confirmations_page<'a>(&'a self, _cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move { Ok(page(Vec::new(), None)) })
        }
    }

    struct FailingTinsFeed {
        calls: Mutex<Vec<Option<String>>>,
    }

    impl ConfirmationFeedReader for FailingTinsFeed {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async move { Err(bir_submit::tins::TinsError::Offline) })
        }

        fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .expect("calls")
                    .push(cursor.map(str::to_owned));
                Ok(page(Vec::new(), None))
            })
        }
    }

    fn item(id: &str, stored_at: i64) -> bir_submit::BirConfirmation {
        bir_submit::BirConfirmation {
            id: id.into(),
            profile_id: "profile-1".into(),
            tin: "123456788".into(),
            file_name: None,
            form_type: None,
            period: None,
            bir_received_at: Some(stored_at - 10),
            received_at: stored_at - 5,
            stored_at,
            size_bytes: 100,
            ticket: None,
            sent_through_share: false,
            access: bir_submit::MailAccess::Own,
            test: false,
            is_new: false,
        }
    }

    fn page(
        items: Vec<bir_submit::BirConfirmation>,
        next_cursor: Option<&str>,
    ) -> bir_submit::BirConfirmationPage {
        bir_submit::BirConfirmationPage {
            confirmations: items,
            next_cursor: next_cursor.map(str::to_owned),
            skipped: 0,
        }
    }

    pub(super) fn submit_relay_1601c(
        db: &Database,
        jti: &str,
    ) -> crate::forms::form_1601c::Form1601CDraft {
        use crate::db::Claim1601CSubmissionResult;

        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        db.save_profile(profile).unwrap();
        let mut queued = crate::filing_queue::mandatory_lab_1601c_draft();
        queued.transition_to_queued().unwrap();
        db.save_queued_1601c_draft(&queued).unwrap();
        let claim = db
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &queued.queued_submission_fingerprint,
                &queued.next_retry_at,
                0,
            )
            .unwrap();
        let Claim1601CSubmissionResult::Claimed { mut draft, token } = claim else {
            panic!("expected claim");
        };
        draft.transition_to_submitted(queued.default_submission_filename(), false);
        draft.relay_ticket_jti = Some(jti.to_string());
        db.finish_claimed_1601c_submission(&draft, &token).unwrap();
        db.get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap()
    }

    fn db_handle() -> Arc<Mutex<Database>> {
        Arc::new(Mutex::new(
            Database::open_in_memory_for_tests().expect("database"),
        ))
    }

    fn seed_feed_poll_job(db: &Arc<Mutex<Database>>) {
        let guard = db.lock().expect("database");
        crate::background_cron::schedule_account_confirmation_poll(&guard);
    }

    fn reconcile_feed_poll(db: &Arc<Mutex<Database>>) -> String {
        let guard = db.lock().expect("database");
        crate::background_cron::reconcile_account_confirmation_poll(&guard);
        guard
            .list_jobs()
            .expect("jobs")
            .into_iter()
            .find(|job| {
                job.command.as_deref()
                    == Some(crate::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
            })
            .expect("feed poll job")
            .status
    }

    async fn sync(
        reader: &dyn ConfirmationFeedReader,
        db: Arc<Mutex<Database>>,
        cause: AccountConfirmationSyncCause,
    ) -> AccountConfirmationSyncOutcome {
        sync_account_confirmations_with(
            reader,
            "https://account.example",
            "user-1",
            db,
            cause,
            None,
        )
        .await
    }

    #[tokio::test]
    async fn a_session_change_during_the_read_stops_before_the_next_page() {
        let _turn = crate::session_epoch::test_turn();
        let before = crate::session_epoch::current();
        crate::session_epoch::set(before + 1_000);
        crate::account_session::cache_owner(None);
        let result = async {
            let reader = EpochChangingFeed {
                tins: account_tins(true),
                epoch: crate::session_epoch::current(),
                changed: Mutex::new(false),
                calls: Mutex::new(Vec::new()),
            };
            let binding = AccountConfirmationSessionBinding {
                owner: crate::account_session::cache_owner_with_generation().0,
                epoch: reader.epoch,
            };
            let outcome = sync_account_confirmations_with(
                &reader,
                "https://account.example",
                "user-1",
                db_handle(),
                AccountConfirmationSyncCause::Open,
                Some(binding),
            )
            .await;
            assert_eq!(
                outcome,
                AccountConfirmationSyncOutcome::Failed(
                    "the account session changed during the feed read".into()
                )
            );
            assert_eq!(*reader.calls.lock().expect("calls"), vec![None]);
        }
        .await;
        crate::session_epoch::set(before);
        crate::account_session::reset_owner_cache_for_tests();
        result
    }

    #[tokio::test]
    async fn a_tin_read_failure_reads_no_confirmation_page() {
        let reader = FailingTinsFeed {
            calls: Mutex::new(Vec::new()),
        };
        let outcome = sync(&reader, db_handle(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Failed(error) = outcome else {
            panic!("a TIN-list failure should fail the check: {outcome:?}");
        };
        assert!(error.contains("Buwiz can't be reached"), "{error}");
        assert!(reader.calls.lock().expect("calls").is_empty());
    }

    #[tokio::test]
    async fn a_successful_tin_read_resolves_an_unknown_feed_share_standing() {
        let mut tins = account_tins(true);
        tins.rows[0].owned_elsewhere = true;
        tins.rows[0].shared = Some(bir_submit::tins::SharedAccess {
            role: bir_submit::tins::ShareRole::File,
            since: Some(1),
        });
        let reader = FlakyTinsFeed {
            tins,
            fail_first: Mutex::new(true),
        };
        let db = db_handle();
        let data = serde_json::json!({
            "submission_filename": "12345678800000-1601Cv2018-092026#123456788@buwiz.com#.xml",
            "submitted_via_relay": false,
            "submitted_dry_run": false,
            "submitted_at": chrono::Utc::now().to_rfc3339(),
            "confirmation_owner_only": false,
            "confirmation_owner_unknown": true,
        })
        .to_string();
        let draft_id = {
            let guard = db.lock().expect("database");
            guard
                .conn
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                     VALUES ('12345678800000', '1601C', 2026, 9, NULL, 'Submitted', ?1)",
                    rusqlite::params![data],
                )
                .expect("draft");
            guard.conn.last_insert_rowid()
        };

        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Scheduled).await;
        assert!(
            matches!(first, AccountConfirmationSyncOutcome::Failed(_)),
            "{first:?}"
        );
        {
            let guard = db.lock().expect("database");
            assert!(
                guard
                    .draft_confirmation_owner_unknown(draft_id)
                    .expect("unknown flag"),
                "the failed read resolves nothing"
            );
        }

        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Scheduled).await;
        assert!(
            matches!(outcome, AccountConfirmationSyncOutcome::Synced { .. }),
            "{outcome:?}"
        );
        let guard = db.lock().expect("database");
        assert!(
            guard
                .draft_confirmation_owner_only(draft_id)
                .expect("owner flag")
        );
        assert!(
            !guard
                .draft_confirmation_owner_unknown(draft_id)
                .expect("unknown flag")
        );
    }

    #[tokio::test]
    async fn a_row_without_a_confirmation_address_reads_nothing() {
        let reader = FakeFeed::new(false, Vec::new());
        let outcome = sync(&reader, db_handle(), AccountConfirmationSyncCause::Open).await;
        assert_eq!(
            outcome,
            AccountConfirmationSyncOutcome::NoConfirmationAddress
        );
        assert!(reader.calls.lock().expect("calls").is_empty());
    }

    #[tokio::test]
    async fn the_first_walk_pages_until_the_end_and_stores_every_item() {
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(page(vec![item("one", 100)], Some("cursor-one"))),
                Ok(page(vec![item("two", 90)], None)),
            ],
        );
        let db = db_handle();
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Synced { pages, items, .. } = outcome else {
            panic!("the first walk should sync: {outcome:?}");
        };
        assert_eq!((pages, items), (2, 2));
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, Some("cursor-one".to_owned())]
        );
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert_eq!(state.newest_stored_at, Some(100));
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_cursor, None);
        assert!(
            guard
                .account_confirmation("https://account.example", "user-1", "one")
                .expect("item")
                .is_some()
        );
        assert!(
            guard
                .account_confirmation("https://account.example", "user-1", "two")
                .expect("item")
                .is_some()
        );
    }

    #[tokio::test]
    async fn unreadable_items_hold_the_page_cursor_for_a_retry() {
        let mut unreadable = page(vec![item("valid", 100)], Some("cursor-one"));
        unreadable.skipped = 3;
        let reader = FakeFeed::new(true, vec![Ok(unreadable)]);
        let db = db_handle();
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Partial {
            pages,
            items,
            skipped,
            ..
        } = outcome
        else {
            panic!("an unreadable item should keep the walk unfinished: {outcome:?}");
        };
        assert_eq!((pages, items, skipped), (1, 1, 3));
        assert_eq!(*reader.calls.lock().expect("calls"), vec![None]);
        {
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert!(state.walk_in_progress);
            assert_eq!(state.walk_cursor, None);
            assert_eq!(state.walk_unreadable_attempts, 1);
            assert!(
                guard
                    .account_confirmation("https://account.example", "user-1", "valid")
                    .expect("item")
                    .is_some(),
                "the readable rows of the page are still stored"
            );
        }

        let _ = sync(&reader, db, AccountConfirmationSyncCause::Open).await;
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, None],
            "the retry asks for the same page instead of moving past the unreadable rows"
        );
    }

    #[tokio::test]
    async fn a_recovered_page_does_not_report_its_own_next_cursor_as_repeated() {
        let mut malformed = page(Vec::new(), Some("cursor-one"));
        malformed.skipped = 1;
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(malformed),
                Ok(page(Vec::new(), Some("cursor-one"))),
                Ok(page(Vec::new(), None)),
            ],
        );
        let db = db_handle();
        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(
            matches!(first, AccountConfirmationSyncOutcome::Partial { .. }),
            "{first:?}"
        );
        let second = sync(&reader, db, AccountConfirmationSyncCause::Open).await;
        assert!(
            matches!(second, AccountConfirmationSyncOutcome::Synced { .. }),
            "the recovered page's unchanged next cursor is the page's own cursor, not a repeat: {second:?}"
        );
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, None, Some("cursor-one".to_owned())]
        );
    }

    #[tokio::test]
    async fn a_malformed_first_page_is_skipped_after_its_bound_and_a_later_exact_ticket_confirms() {
        let db = db_handle();
        let submitted = {
            let guard = db.lock().expect("database");
            submit_relay_1601c(&guard, "jti-after-malformed")
        };
        let unix = chrono::Utc::now().timestamp() + 120;
        let mut confirmation = item("exact-after-malformed", unix);
        confirmation.tin = submitted.tin.clone();
        confirmation.file_name = submitted.submission_filename.clone();
        confirmation.form_type = Some("1601Cv2018".into());
        confirmation.period = Some("092026".into());
        confirmation.ticket = Some("jti-after-malformed".into());
        let mut malformed = page(Vec::new(), Some("cursor-two"));
        malformed.skipped = 1;
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(malformed.clone()),
                Ok(malformed.clone()),
                Ok(malformed),
                Ok(page(vec![confirmation], None)),
            ],
        );

        for attempt in 1..=2 {
            let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
            assert!(
                matches!(outcome, AccountConfirmationSyncOutcome::Partial { .. }),
                "try {attempt} still holds the malformed page: {outcome:?}"
            );
        }
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Synced {
            pages,
            items,
            skipped,
            matches,
        } = outcome
        else {
            panic!("the third malformed read is counted and skipped: {outcome:?}");
        };
        assert_eq!((pages, items, skipped), (2, 1, 1));
        assert_eq!(matches.confirmed, 1);
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, None, None, Some("cursor-two".to_owned())]
        );
        let guard = db.lock().expect("database");
        let confirmed = guard
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, crate::forms::FilingStatus::Confirmed);
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_unreadable_attempts, 0);
    }

    #[tokio::test]
    async fn first_page_errors_do_not_reset_the_unreadable_retry_count() {
        let db = db_handle();
        let mut malformed = page(Vec::new(), Some("cursor-two"));
        malformed.skipped = 1;
        let error = || bir_submit::ClientError::Network("offline".into());
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(malformed.clone()),
                Err(error()),
                Ok(malformed.clone()),
                Err(error()),
                Ok(malformed),
            ],
        );

        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(
            first,
            AccountConfirmationSyncOutcome::Partial { .. }
        ));
        let second = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(second, AccountConfirmationSyncOutcome::Failed(_)));
        {
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert_eq!(state.walk_unreadable_attempts, 1);
        }

        let third = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(
            third,
            AccountConfirmationSyncOutcome::Partial { .. }
        ));
        let fourth = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(fourth, AccountConfirmationSyncOutcome::Failed(_)));
        {
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert_eq!(state.walk_unreadable_attempts, 2);
        }

        let fifth = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Synced { skipped, .. } = fifth else {
            panic!("the third malformed read still reaches its skip bound: {fifth:?}");
        };
        assert_eq!(skipped, 1);
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, None, None, None, None, Some("cursor-two".to_owned())]
        );
    }

    #[tokio::test]
    async fn a_repeated_empty_page_cursor_ends_the_walk() {
        let reader = RepeatingEmptyFeed {
            tins: account_tins(true),
            calls: Mutex::new(Vec::new()),
        };
        let db = db_handle();
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Failed(error) = outcome else {
            panic!("a repeated cursor is a server failure, not a completed walk: {outcome:?}");
        };
        assert!(
            error.contains("repeated a confirmation feed cursor"),
            "{error}"
        );
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, Some("cursor-one".to_owned())]
        );
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_cursor, None);
    }

    #[tokio::test]
    async fn the_page_cap_stops_one_check_and_the_next_check_resumes() {
        let mut answers = Vec::new();
        for index in 0..CONFIRMATION_FEED_PAGE_LIMIT {
            let cursor = format!("cursor-{index}");
            answers.push(Ok(page(
                vec![item(&format!("item-{index}"), 10_000 - index as i64)],
                Some(&cursor),
            )));
        }
        answers.push(Ok(page(vec![item("last", 9_000)], None)));
        let reader = FakeFeed::new(true, answers);
        let db = db_handle();
        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Partial { pages, .. } = first else {
            panic!("the capped walk should stop unfinished without failing: {first:?}");
        };
        assert_eq!(pages, CONFIRMATION_FEED_PAGE_LIMIT);
        assert_eq!(reader.calls.lock().expect("calls").len(), 50);
        {
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert!(state.walk_in_progress);
            assert_eq!(state.walk_cursor.as_deref(), Some("cursor-49"));
            assert_eq!(state.walk_seen_cursors.len(), 50);
            assert!(
                state
                    .walk_seen_cursors
                    .iter()
                    .any(|cursor| cursor == "cursor-49")
            );
            assert!(
                guard
                    .list_jobs()
                    .expect("jobs")
                    .iter()
                    .any(|job| job.command.as_deref()
                        == Some(crate::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
                        && job.status == "Queued"),
                "the capped walk leaves its continuation job queued"
            );
        }

        let second = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(
            matches!(second, AccountConfirmationSyncOutcome::Synced { .. }),
            "{second:?}"
        );
        assert_eq!(reader.calls.lock().expect("calls").len(), 51);
    }

    #[tokio::test]
    async fn skipped_feed_items_are_counted_and_retried() {
        let mut answer = page(vec![item("one", 100)], None);
        answer.skipped = 2;
        let reader = FakeFeed::new(true, vec![Ok(answer)]);
        let outcome = sync(&reader, db_handle(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Partial { items, skipped, .. } = outcome else {
            panic!("an unreadable item should keep the walk unfinished: {outcome:?}");
        };
        assert_eq!((items, skipped), (1, 2));
    }

    #[tokio::test]
    async fn an_incremental_walk_stops_only_after_the_ten_minute_margin() {
        let db = db_handle();
        {
            let guard = db.lock().expect("database");
            let mut state = AccountConfirmationFeedState::new("https://account.example", "user-1");
            state.newest_stored_at = Some(10_000);
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save state");
        }
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(page(vec![item("new", 10_050)], Some("cursor-one"))),
                Ok(page(vec![item("floor", 9_399)], Some("cursor-two"))),
            ],
        );
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::Synced { pages, .. } = outcome else {
            panic!("the incremental walk should sync: {outcome:?}");
        };
        assert_eq!(pages, 2);
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![None, Some("cursor-one".to_owned())]
        );
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert_eq!(state.newest_stored_at, Some(10_050));
    }

    #[tokio::test]
    async fn a_rate_limited_walk_resumes_its_cursor_after_retry_after() {
        let db = db_handle();
        let limited = bir_submit::ClientError::NotATry {
            status: 429,
            code: "rate_limited".into(),
            message: "wait".into(),
            wait_until: Some(chrono::Utc::now() + chrono::Duration::seconds(60)),
        };
        let reader = FakeFeed::new(
            true,
            vec![
                Ok(page(vec![item("one", 100)], Some("cursor-one"))),
                Err(limited),
                Ok(page(vec![item("two", 90)], None)),
            ],
        );
        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(
            first,
            AccountConfirmationSyncOutcome::RateLimited { .. }
        ));
        {
            let guard = db.lock().expect("database");
            let mut state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert!(state.walk_in_progress);
            assert_eq!(state.walk_cursor.as_deref(), Some("cursor-one"));
            state.retry_after_unix = Some(chrono::Utc::now().timestamp() - 1);
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save retry");
        }
        let second = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(matches!(
            second,
            AccountConfirmationSyncOutcome::Synced { .. }
        ));
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![
                None,
                Some("cursor-one".to_owned()),
                Some("cursor-one".to_owned())
            ]
        );
    }

    #[tokio::test]
    async fn a_saved_retry_after_reads_no_tin_list_or_feed_page() {
        let db = db_handle();
        let retry = chrono::Utc::now().timestamp() + 60;
        {
            let guard = db.lock().expect("database");
            let mut state = AccountConfirmationFeedState::new("https://account.example", "user-1");
            state.retry_after_unix = Some(retry);
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save retry");
        }
        let reader = FakeFeed::new(true, Vec::new());
        let outcome = sync(&reader, db, AccountConfirmationSyncCause::Open).await;
        assert_eq!(
            outcome,
            AccountConfirmationSyncOutcome::RateLimited {
                retry_after_unix: Some(retry)
            }
        );
        assert_eq!(*reader.tin_calls.lock().expect("tin calls"), 0);
        assert!(reader.calls.lock().expect("calls").is_empty());
    }

    #[tokio::test]
    async fn a_server_429_uses_its_own_retry_after_time() {
        let db = db_handle();
        let now = chrono::Utc::now();
        let limited = bir_submit::ClientError::Server {
            status: 429,
            code: "too_many_feed_reads".into(),
            message: "wait".into(),
            retry_after: Some(now + chrono::Duration::seconds(42)),
        };
        let reader = FakeFeed::new(true, vec![Err(limited)]);
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        let AccountConfirmationSyncOutcome::RateLimited { retry_after_unix } = outcome else {
            panic!("the server 429 should be a rate limit: {outcome:?}");
        };
        assert_eq!(
            retry_after_unix,
            Some((now + chrono::Duration::seconds(42)).timestamp())
        );
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert_eq!(state.retry_after_unix, retry_after_unix);
    }

    #[tokio::test]
    async fn a_lost_confirmation_address_forgets_an_interrupted_walk() {
        let db = db_handle();
        {
            let guard = db.lock().expect("database");
            let mut state = AccountConfirmationFeedState::new("https://account.example", "user-1");
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-one".into());
            state.walk_seen_cursors = vec!["cursor-one".into()];
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save state");
        }
        seed_feed_poll_job(&db);
        let reader = FakeFeed::new(false, Vec::new());
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Scheduled).await;
        assert_eq!(
            outcome,
            AccountConfirmationSyncOutcome::NoConfirmationAddress
        );
        assert!(reader.calls.lock().expect("calls").is_empty());
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_cursor, None);
        assert!(state.walk_seen_cursors.is_empty());
        drop(guard);
        assert_eq!(reconcile_feed_poll(&db), "Archived");
    }

    fn server_failure() -> bir_submit::ClientError {
        bir_submit::ClientError::Server {
            status: 500,
            code: "server_error".into(),
            message: "try later".into(),
            retry_after: None,
        }
    }

    #[tokio::test]
    async fn a_first_page_failure_leaves_no_walk_to_resume() {
        let db = db_handle();
        let reader = FakeFeed::new(true, vec![Err(server_failure())]);
        let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(
            matches!(outcome, AccountConfirmationSyncOutcome::Failed(_)),
            "{outcome:?}"
        );
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_cursor, None);
    }

    #[tokio::test]
    async fn a_stored_cursor_is_forgotten_after_three_failed_resumes() {
        let db = db_handle();
        {
            let guard = db.lock().expect("database");
            let mut state = AccountConfirmationFeedState::new("https://account.example", "user-1");
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-one".into());
            state.walk_seen_cursors = vec!["cursor-one".into()];
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save state");
        }
        seed_feed_poll_job(&db);
        for failure_count in 1..=CONFIRMATION_FEED_CURSOR_FAILURE_LIMIT {
            let reader = FakeFeed::new(true, vec![Err(server_failure())]);
            let outcome = sync(&reader, db.clone(), AccountConfirmationSyncCause::Scheduled).await;
            assert!(
                matches!(outcome, AccountConfirmationSyncOutcome::Failed(_)),
                "{outcome:?}"
            );
            assert_eq!(
                *reader.calls.lock().expect("calls"),
                vec![Some("cursor-one".to_owned())]
            );
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            if failure_count < CONFIRMATION_FEED_CURSOR_FAILURE_LIMIT {
                assert!(state.walk_in_progress);
                assert_eq!(state.walk_cursor_failures, failure_count);
            } else {
                assert!(!state.walk_in_progress);
                assert_eq!(state.walk_cursor, None);
                assert_eq!(state.walk_cursor_failures, 0);
            }
            drop(guard);
            assert_eq!(
                reconcile_feed_poll(&db),
                if failure_count < CONFIRMATION_FEED_CURSOR_FAILURE_LIMIT {
                    "Queued"
                } else {
                    "Archived"
                }
            );
        }
    }

    #[tokio::test]
    async fn the_seen_cursors_of_an_interrupted_walk_end_a_long_cycle() {
        let db = db_handle();
        seed_feed_poll_job(&db);
        let mut answers = Vec::new();
        for page_number in 1..=CONFIRMATION_FEED_PAGE_LIMIT {
            answers.push(Ok(page(
                vec![item(
                    &format!("page-{page_number}"),
                    1_000 - page_number as i64,
                )],
                Some(&format!("cursor-{page_number}")),
            )));
        }
        answers.push(Ok(page(vec![item("cycle", 949)], Some("cursor-1"))));
        let reader = FakeFeed::new(true, answers);

        let first = sync(&reader, db.clone(), AccountConfirmationSyncCause::Open).await;
        assert!(
            matches!(first, AccountConfirmationSyncOutcome::Partial { .. }),
            "{first:?}"
        );
        {
            let guard = db.lock().expect("database");
            let state = guard
                .account_confirmation_feed_state("https://account.example", "user-1")
                .expect("state")
                .expect("saved state");
            assert!(state.walk_in_progress);
            assert_eq!(state.walk_cursor.as_deref(), Some("cursor-50"));
            assert_eq!(state.walk_seen_cursors.len(), CONFIRMATION_FEED_PAGE_LIMIT);
        }

        let second = sync(&reader, db.clone(), AccountConfirmationSyncCause::Scheduled).await;
        assert!(
            matches!(second, AccountConfirmationSyncOutcome::Failed(ref error) if error.contains("repeated")),
            "{second:?}"
        );
        let calls = reader.calls.lock().expect("calls");
        assert_eq!(calls.len(), CONFIRMATION_FEED_PAGE_LIMIT + 1);
        assert_eq!(
            calls[CONFIRMATION_FEED_PAGE_LIMIT].as_deref(),
            Some("cursor-50")
        );
        drop(calls);
        let guard = db.lock().expect("database");
        let state = guard
            .account_confirmation_feed_state("https://account.example", "user-1")
            .expect("state")
            .expect("saved state");
        assert!(!state.walk_in_progress);
        assert_eq!(state.walk_cursor, None);
        drop(guard);
        assert_eq!(reconcile_feed_poll(&db), "Archived");
    }

    #[tokio::test]
    async fn a_scheduled_check_resumes_an_interrupted_walk_without_a_waiting_return() {
        let db = db_handle();
        {
            let guard = db.lock().expect("database");
            let mut state = AccountConfirmationFeedState::new("https://account.example", "user-1");
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-one".into());
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save state");
        }
        let reader = FakeFeed::new(true, vec![Ok(page(vec![item("older", 90)], None))]);
        let outcome = sync(&reader, db, AccountConfirmationSyncCause::Scheduled).await;
        assert!(
            matches!(outcome, AccountConfirmationSyncOutcome::Synced { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            *reader.calls.lock().expect("calls"),
            vec![Some("cursor-one".to_owned())]
        );
    }

    #[tokio::test]
    async fn a_scheduled_check_with_no_waiting_feed_path_return_reads_nothing() {
        let reader = FakeFeed::new(true, Vec::new());
        let outcome = sync(
            &reader,
            db_handle(),
            AccountConfirmationSyncCause::Scheduled,
        )
        .await;
        assert_eq!(outcome, AccountConfirmationSyncOutcome::NoWaitingReturn);
        assert!(reader.calls.lock().expect("calls").is_empty());
    }
}
