//! Mail's part of a check. The read marks go out and the boxes come in; then
//! the feed is read when it has a letter that is not here, and the rows that
//! are new in the boxes are read each on its own.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use bir_submit::{ClientError, MAIL_READ_LIMIT, MailBoxes};

use super::{
    AccountConfirmationSessionBinding, AccountConfirmationSyncCause as Cause,
    AccountConfirmationSyncOutcome as Outcome, CONFIRMATION_FEED_PAGE_LIMIT,
    ConfirmationFeedReader, feed_error_text, lock_database, rate_limit_retry_after, read_feed,
};
use crate::confirmations::match_account_confirmations;
use crate::db::{AccountConfirmationFeedState, AccountMail, Database, DbError};

/// The server is asked for the boxes at most once in this many seconds.
const ASK_AGAIN: i64 = 60;
/// How long the worker waits between two checks, and after one that failed.
const ASK_EVERY: i64 = 10 * 60;
const ASK_AFTER_FAILURE: i64 = 2 * 60;
/// No server asks for a longer pause: a later time comes from a clock that was wrong.
const LONGEST_PAUSE: i64 = 60 * 60;
/// One check sends at most this many calls with read marks. The rest waits.
const MARK_CALLS: usize = 10;

/// Whether `now` is outside the `seconds` after `at`. A time in the future
/// comes from a clock that was wrong and holds nothing back.
fn passed(at: Option<i64>, seconds: i64, now: i64) -> bool {
    at.is_none_or(|at| !(at..at + seconds).contains(&now))
}

/// Whether the server can be asked for the boxes at `now`.
fn may_ask(mail: &AccountMail, now: i64) -> bool {
    let paused =
        (mail.retry_after).is_some_and(|until| (now + 1..now + LONGEST_PAUSE).contains(&until));
    !paused && passed(mail.asked_at, ASK_AGAIN, now)
}

static WANTED: AtomicBool = AtomicBool::new(false);

/// The owner is back at the app: the worker's next round asks for new letters.
pub fn want_mail_check() {
    WANTED.store(true, Ordering::SeqCst);
}

/// Whether the worker should ask for new letters now.
pub(crate) fn mail_check_due(db: &Database) -> Result<bool, DbError> {
    let wanted = WANTED.swap(false, Ordering::SeqCst);
    check_due(db, wanted, chrono::Utc::now().timestamp())
}

fn check_due(db: &Database, wanted: bool, now: i64) -> Result<bool, DbError> {
    let Some((mail, unsent)) = db.last_asked_mail()? else {
        return Ok(true);
    };
    let waited = match mail.failed_at {
        Some(at) => passed(Some(at), ASK_AFTER_FAILURE, now),
        None => {
            let unfinished = mail.on && (unsent || !mail.unwalked_rows().is_empty());
            wanted || unfinished || passed(mail.asked_at, ASK_EVERY, now)
        }
    };
    Ok(waited && may_ask(&mail, now))
}

/// What came of the question for the boxes.
enum Answer {
    On(MailBoxes),
    Off,
    /// The last question is less than a minute old, or the server wants none.
    NotNow,
    Failed(String),
    SignedOut,
}

/// One check of one account on one server.
pub(super) struct Check<'a> {
    pub reader: &'a dyn ConfirmationFeedReader,
    pub server_url: &'a str,
    pub account_key: &'a str,
    pub db: &'a std::sync::Arc<std::sync::Mutex<Database>>,
    pub session: Option<&'a AccountConfirmationSessionBinding>,
}

impl Check<'_> {
    /// A check that asks for the boxes. At `Open` the feed is read without
    /// them too, as it was before Mail.
    pub(super) async fn run(&self, cause: Cause) -> Outcome {
        let before = self.revision();
        let answer = self.ask().await;
        let unanswered = matches!(answer, Answer::Failed(_));
        if matches!(answer, Answer::On(_) | Answer::Off) {
            // A return sent for a client waits for a letter while its mail is lent.
            self.keep(|db| {
                crate::background_cron::reconcile_account_confirmation_poll(db);
                Ok(())
            });
        }
        let outcome = match answer {
            Answer::SignedOut => return Outcome::SignedOut,
            Answer::On(boxes) => self.read_letters(cause, &boxes).await,
            _ if cause == Cause::Open => self.read_feed(cause).await,
            Answer::Failed(error) => Outcome::Failed(error),
            Answer::Off | Answer::NotNow => Outcome::NoWaitingReturn,
        };
        if self.signed_out() {
            return outcome;
        }
        if unanswered || matches!(outcome, Outcome::Failed(_)) {
            let now = chrono::Utc::now().timestamp();
            self.keep(|db| {
                db.change_account_mail(self.server_url, self.account_key, |mail| {
                    mail.failed_at = Some(now);
                })
            });
        }
        if cause == Cause::Mail && self.revision() != before {
            crate::ipc::post_db_changed();
        }
        outcome
    }

    fn signed_out(&self) -> bool {
        self.session.is_some_and(|session| !session.valid())
    }

    fn with_db<T>(&self, work: impl FnOnce(&Database) -> Result<T, DbError>) -> Result<T, DbError> {
        lock_database(self.db).and_then(|guard| work(&guard))
    }

    /// A write that the check does not depend on.
    fn keep<T>(&self, work: impl FnOnce(&Database) -> Result<T, DbError>) {
        if let Err(error) = self.with_db(work) {
            tracing::warn!("Mail: a change could not be kept: {error}");
        }
    }

    fn revision(&self) -> Option<u64> {
        self.with_db(|db| db.mail_contents(self.server_url, self.account_key, chrono::Utc::now()))
            .ok()
            .map(|contents| contents.revision())
    }

    async fn read_feed(&self, cause: Cause) -> Outcome {
        read_feed(
            self.reader,
            self.server_url,
            self.account_key,
            self.db,
            cause,
            self.session,
        )
        .await
    }

    async fn ask(&self) -> Answer {
        let now = chrono::Utc::now().timestamp();
        let here = self.with_db(|db| {
            let mail = db.account_mail(self.server_url, self.account_key)?;
            Ok((
                mail,
                db.unsent_mail_marks(self.server_url, self.account_key)?,
            ))
        });
        let (mail, unsent) = match here {
            Ok(here) => here,
            Err(error) => return Answer::Failed(error.to_string()),
        };
        if !may_ask(&mail, now) {
            return Answer::NotNow;
        }
        for ids in unsent.chunks(MAIL_READ_LIMIT).take(MARK_CALLS) {
            let sent = self.reader.mark_mail_read(ids).await;
            if self.signed_out() {
                return Answer::SignedOut;
            }
            match sent {
                Ok(()) => {
                    self.keep(|db| db.mail_marks_sent(self.server_url, self.account_key, ids))
                }
                Err(error) if rate_limit_retry_after(&error, now).is_some() => {
                    return self.refused(&error, now);
                }
                // They go out with the next check. Until then this device's
                // marks win over the server's list.
                Err(error) => {
                    tracing::warn!("Mail: read marks not sent: {}", feed_error_text(&error));
                    break;
                }
            }
        }
        let boxes = self.reader.mail_boxes().await;
        if self.signed_out() {
            return Answer::SignedOut;
        }
        let boxes = match boxes {
            Ok(boxes) => boxes,
            Err(error) => return self.refused(&error, now),
        };
        let kept = self.with_db(|db| {
            db.store_mail_answer(self.server_url, self.account_key, boxes.as_ref(), now)
        });
        match (kept, boxes) {
            (Err(error), _) => Answer::Failed(error.to_string()),
            (Ok(_), Some(boxes)) => Answer::On(boxes),
            (Ok(_), None) => Answer::Off,
        }
    }

    fn refused(&self, error: &ClientError, now: i64) -> Answer {
        let Some(until) = rate_limit_retry_after(error, now) else {
            return Answer::Failed(feed_error_text(error));
        };
        self.keep(|db| {
            db.change_account_mail(self.server_url, self.account_key, |mail| {
                mail.asked_at = Some(now);
                mail.retry_after = until;
            })
        });
        Answer::NotNow
    }

    async fn read_letters(&self, cause: Cause, boxes: &MailBoxes) -> Outcome {
        let due = match self.with_db(|db| self.feed_is_due(db, boxes)) {
            Ok(due) => due,
            Err(error) => return Outcome::Failed(error.to_string()),
        };
        let mut outcome = if due {
            self.read_feed(cause).await
        } else {
            self.match_letters()
        };
        if let Outcome::Synced { matches, .. } = &outcome {
            let confirmed = matches.confirmed;
            match self.read_new_rows().await {
                Ok(0) => {}
                // A lent letter can be for a return that was sent from here.
                Ok(_) => {
                    outcome = self.match_letters();
                    if let Outcome::Synced { matches, .. } = &mut outcome {
                        matches.confirmed += confirmed;
                    }
                }
                Err(end) => outcome = end,
            }
        }
        if !self.signed_out() {
            self.keep(|db| db.apply_unread_mail(self.server_url, self.account_key, boxes));
        }
        outcome
    }

    /// Whether the feed has, or may have, a letter that is not here.
    fn feed_is_due(&self, db: &Database, boxes: &MailBoxes) -> Result<bool, DbError> {
        let mail = db.account_mail(self.server_url, self.account_key)?;
        let feed = db.account_confirmation_feed_state(self.server_url, self.account_key)?;
        let newest_here = feed.as_ref().and_then(|feed| feed.newest_stored_at);
        Ok(mail.walking.is_some()
            || feed.is_some_and(|feed| feed.walk_in_progress)
            || boxes.newest_stored_at > newest_here
            || db.mail_lacks_a_letter(
                self.server_url,
                self.account_key,
                boxes.unread.as_deref().unwrap_or_default(),
            )?)
    }

    fn match_letters(&self) -> Outcome {
        match self.with_db(|db| match_account_confirmations(db, self.server_url, self.account_key))
        {
            Ok(matches) => Outcome::Synced {
                pages: 0,
                items: 0,
                skipped: 0,
                matches,
            },
            Err(error) => Outcome::Failed(error.to_string()),
        }
    }

    /// The letters of rows that came into the boxes after the whole walk: the
    /// feed's own walk stops before it reaches the older ones. The answer is
    /// how many letters came. A row that finds no room in this check is read
    /// in the next one.
    async fn read_new_rows(&self) -> Result<usize, Outcome> {
        let failed = |error: DbError| Outcome::Failed(error.to_string());
        let rows = self
            .with_db(|db| db.account_mail(self.server_url, self.account_key))
            .map_err(failed)?
            .unwalked_rows();
        let (mut pages, mut letters) = (0, 0);
        for row in rows {
            let before = pages;
            let mut cursor: Option<String> = None;
            let mut seen = HashSet::new();
            loop {
                if before > 0 && pages == CONFIRMATION_FEED_PAGE_LIMIT {
                    return Ok(letters);
                }
                self.may_read_letters()?;
                let page = self.reader.row_page(&row, cursor.as_deref()).await;
                if self.signed_out() {
                    return Err(Outcome::SignedOut);
                }
                let page = page.map_err(|error| self.letters_refused(&error))?;
                self.with_db(|db| {
                    db.store_mail_letters(self.server_url, self.account_key, &page.confirmations)
                })
                .map_err(failed)?;
                pages += 1;
                letters += page.confirmations.len();
                cursor = page.next_cursor.filter(|next| seen.insert(next.clone()));
                if cursor.is_none() || pages - before == CONFIRMATION_FEED_PAGE_LIMIT {
                    break;
                }
            }
            self.with_db(|db| {
                db.change_account_mail(self.server_url, self.account_key, |mail| {
                    mail.walked.push(row);
                })
            })
            .map_err(failed)?;
        }
        Ok(letters)
    }

    fn feed_state(&self, db: &Database) -> Result<AccountConfirmationFeedState, DbError> {
        Ok(db
            .account_confirmation_feed_state(self.server_url, self.account_key)?
            .unwrap_or_else(|| {
                AccountConfirmationFeedState::new(self.server_url, self.account_key)
            }))
    }

    /// The rows' pages count for the same limit of the server as the feed's.
    fn may_read_letters(&self) -> Result<(), Outcome> {
        let state = (self.with_db(|db| self.feed_state(db)))
            .map_err(|error| Outcome::Failed(error.to_string()))?;
        let now = chrono::Utc::now().timestamp();
        match state.retry_after_unix.filter(|until| *until > now) {
            Some(until) => Err(Outcome::RateLimited {
                retry_after_unix: Some(until),
            }),
            None => Ok(()),
        }
    }

    fn letters_refused(&self, error: &ClientError) -> Outcome {
        let Some(until) = rate_limit_retry_after(error, chrono::Utc::now().timestamp()) else {
            return Outcome::Failed(feed_error_text(error));
        };
        self.keep(|db| {
            db.save_account_confirmation_feed_state(&AccountConfirmationFeedState {
                retry_after_unix: until,
                ..self.feed_state(db)?
            })
        });
        Outcome::RateLimited {
            retry_after_unix: until,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use bir_submit::{BirConfirmation, BirConfirmationPage, MailAccess};
    use serde_json::json;

    use super::super::tests::submit_relay_1601c;
    use super::super::{FeedPageFuture, MailFuture, TinsFuture, sync_account_confirmations_with};
    use super::*;

    const SERVER: &str = "https://account.example";
    const ACCOUNT: &str = "user-1";

    #[derive(Clone, Copy)]
    enum Fault {
        NoAnswer,
        TooMany,
    }

    /// A server that gives two letters on a page and notes what it is asked.
    struct Server {
        on: bool,
        /// The account's rows with a box; the first is its own, the rest are lent.
        rows: Vec<&'static str>,
        /// The newest first.
        letters: Vec<BirConfirmation>,
        unread: Vec<&'static str>,
        /// What goes wrong with the questions that begin like this.
        fault: Option<(&'static str, Fault)>,
        ends_session: bool,
        asked: Mutex<Vec<String>>,
    }

    fn letter(id: &str, row: &str, days_ago: i64) -> BirConfirmation {
        let received_at = chrono::Utc::now().timestamp() - days_ago * 24 * 60 * 60;
        BirConfirmation {
            id: id.into(),
            profile_id: row.into(),
            tin: "123-456-788-00000".into(),
            file_name: None,
            form_type: None,
            period: None,
            bir_received_at: Some(received_at - 60),
            received_at,
            stored_at: received_at,
            size_bytes: 100,
            ticket: None,
            sent_through_share: false,
            access: if row == "row-1" {
                MailAccess::Own
            } else {
                MailAccess::Lent
            },
            test: false,
            is_new: false,
        }
    }

    impl Server {
        /// Five letters in two rows.
        fn new() -> Self {
            Self {
                on: true,
                rows: vec!["row-1", "row-2"],
                letters: vec![
                    letter("e", "row-1", 1),
                    letter("d", "row-2", 2),
                    letter("c", "row-1", 3),
                    letter("b", "row-2", 4),
                    letter("a", "row-1", 5),
                ],
                unread: Vec::new(),
                fault: None,
                ends_session: false,
                asked: Mutex::new(Vec::new()),
            }
        }

        fn hears(&self, question: String) -> Result<(), ClientError> {
            let fault = self
                .fault
                .filter(|(which, _)| question.starts_with(which))
                .map(|(_, fault)| fault);
            self.asked.lock().unwrap().push(question);
            match fault {
                None => Ok(()),
                Some(Fault::NoAnswer) => Err(ClientError::Network("no answer".into())),
                Some(Fault::TooMany) => Err(ClientError::NotATry {
                    status: 429,
                    code: "rate_limited".into(),
                    message: "too many".into(),
                    wait_until: Some(chrono::Utc::now() + chrono::Duration::minutes(5)),
                }),
            }
        }

        fn page(
            &self,
            of: &str,
            cursor: Option<&str>,
            wanted: impl Fn(&BirConfirmation) -> bool,
        ) -> Result<BirConfirmationPage, ClientError> {
            let cursor = cursor.unwrap_or("0");
            self.hears(format!("{of} {cursor}"))?;
            let from: usize = cursor.parse().unwrap();
            let rest: Vec<_> = (self.letters.iter())
                .filter(|letter| self.rows.contains(&letter.profile_id.as_str()) && wanted(letter))
                .skip(from)
                .collect();
            Ok(BirConfirmationPage {
                confirmations: rest
                    .iter()
                    .take(2)
                    .map(|letter| (*letter).clone())
                    .collect(),
                next_cursor: (rest.len() > 2).then(|| (from + 2).to_string()),
                skipped: 0,
            })
        }

        fn boxes(&self) -> MailBoxes {
            let branches: Vec<_> = (self.rows.iter().enumerate())
                .map(|(number, row)| {
                    json!({
                        "profile_id": row,
                        "code": format!("{number:05}"),
                        "access": if number == 0 { "own" } else { "lent" },
                    })
                })
                .collect();
            let newest = (self.letters.iter())
                .filter(|letter| self.rows.contains(&letter.profile_id.as_str()))
                .map(|letter| letter.stored_at)
                .max();
            serde_json::from_value(json!({
                "boxes": [{
                    "tin": "123-456-788",
                    "address": "123456788@buwiz.com",
                    "branches": branches,
                }],
                "unread": self.unread,
                "newest_stored_at": newest,
            }))
            .unwrap()
        }
    }

    impl ConfirmationFeedReader for Server {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            Box::pin(async {
                self.asked.lock().unwrap().push("tins".into());
                Ok(super::super::tests::account_tins(true))
            })
        }

        fn confirmations_page<'a>(&'a self, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move { self.page("feed", cursor, |_| true) })
        }

        fn row_page<'a>(&'a self, row: &'a str, cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            Box::pin(async move { self.page(row, cursor, |letter| letter.profile_id == row) })
        }

        fn mail_boxes(&self) -> MailFuture<'_, Option<MailBoxes>> {
            Box::pin(async {
                self.hears("boxes".into())?;
                if self.ends_session {
                    crate::session_epoch::set(crate::session_epoch::current() + 1);
                }
                Ok(self.on.then(|| self.boxes()))
            })
        }

        fn mark_mail_read<'a>(&'a self, ids: &'a [String]) -> MailFuture<'a, ()> {
            Box::pin(async move { self.hears(format!("read {}", ids.join(" "))) })
        }
    }

    type Db = Arc<Mutex<Database>>;

    fn database() -> Db {
        Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()))
    }

    async fn check_with(
        server: &Server,
        db: &Db,
        cause: Cause,
        session: Option<AccountConfirmationSessionBinding>,
    ) -> (Outcome, Vec<String>) {
        let outcome =
            sync_account_confirmations_with(server, SERVER, ACCOUNT, db.clone(), cause, session)
                .await;
        (outcome, std::mem::take(&mut server.asked.lock().unwrap()))
    }

    /// What one check for Mail asks the server.
    async fn check(server: &Server, db: &Db) -> (Outcome, Vec<String>) {
        check_with(server, db, Cause::Mail, None).await
    }

    /// The same, more than a minute after the check before it.
    async fn later(server: &Server, db: &Db) -> (Outcome, Vec<String>) {
        (db.lock().unwrap())
            .change_account_mail(SERVER, ACCOUNT, |mail| mail.asked_at = None)
            .unwrap();
        check(server, db).await
    }

    fn mail(db: &Db) -> AccountMail {
        db.lock().unwrap().account_mail(SERVER, ACCOUNT).unwrap()
    }

    fn letters(db: &Db) -> Vec<crate::db::AccountConfirmation> {
        let db = db.lock().unwrap();
        let contents = db.mail_contents(SERVER, ACCOUNT, chrono::Utc::now());
        contents.unwrap().letters
    }

    fn here(db: &Db) -> Vec<String> {
        letters(db).into_iter().map(|letter| letter.id).collect()
    }

    fn new(db: &Db) -> Vec<String> {
        let new = letters(db).into_iter().filter(|letter| letter.is_new);
        new.map(|letter| letter.id).collect()
    }

    fn synced(outcome: &Outcome) -> bool {
        matches!(outcome, Outcome::Synced { .. })
    }

    #[tokio::test]
    async fn the_whole_feed_is_read_once_and_then_only_what_is_new() {
        let mut server = Server::new();
        let db = database();
        // The feed was read up to its newest letter before Mail came on.
        let mut feed = AccountConfirmationFeedState::new(SERVER, ACCOUNT);
        feed.newest_stored_at = Some(server.letters[0].stored_at);
        (db.lock().unwrap())
            .store_account_confirmation_page(&feed, &server.letters[..1])
            .unwrap();

        let (outcome, asked) = check(&server, &db).await;
        assert!(synced(&outcome), "{outcome:?}");
        assert_eq!(asked, ["boxes", "feed 0", "feed 2", "feed 4"]);
        assert_eq!(here(&db), ["e", "d", "c", "b", "a"]);
        assert!(mail(&db).unwalked_rows().is_empty());

        let again = check(&server, &db).await;
        assert_eq!(again, (Outcome::NoWaitingReturn, Vec::new()));
        assert_eq!(later(&server, &db).await.1, ["boxes"]);

        // The walk ends a little below the newest letter that was here.
        server.letters.insert(0, letter("f", "row-1", 0));
        assert_eq!(later(&server, &db).await.1, ["boxes", "feed 0", "feed 2"]);
        assert_eq!(here(&db)[0], "f");
        assert_eq!(later(&server, &db).await.1, ["boxes"]);
    }

    /// The letters of a TIN that was lent today are older than the newest one
    /// here, where the feed's walk stops.
    #[tokio::test]
    async fn a_row_that_came_later_is_read_on_its_own() {
        let mut server = Server::new();
        let db = database();
        check(&server, &db).await;
        server.rows.push("row-3");
        for (id, days_ago) in [("z", 7), ("y", 8), ("x", 9)] {
            server.letters.push(letter(id, "row-3", days_ago));
        }

        // Broken off after its first page it begins again, and no letter is here twice.
        server.fault = Some(("row-3 2", Fault::NoAnswer));
        let (outcome, asked) = later(&server, &db).await;
        assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
        assert_eq!(asked, ["boxes", "row-3 0", "row-3 2"]);
        assert_eq!(here(&db), ["e", "d", "c", "b", "a", "z", "y"]);
        assert!(mail(&db).failed_at.is_some());
        server.fault = None;
        let (outcome, asked) = later(&server, &db).await;
        assert!(synced(&outcome), "{outcome:?}");
        assert_eq!(asked, ["boxes", "row-3 0", "row-3 2"]);
        assert_eq!(here(&db), ["e", "d", "c", "b", "a", "z", "y", "x"]);
        assert_eq!(later(&server, &db).await.1, ["boxes"]);

        server.rows.pop();
        assert_eq!(later(&server, &db).await.1, ["boxes"]);
        assert_eq!(here(&db), ["e", "d", "c", "b", "a"]);
    }

    #[tokio::test]
    async fn a_lent_letter_confirms_the_return_that_was_sent_from_here() {
        let mut server = Server::new();
        let db = database();
        check(&server, &db).await;
        let sent = submit_relay_1601c(&db.lock().unwrap(), "ticket-1");
        server.rows.push("row-3");
        server.letters.push(BirConfirmation {
            tin: sent.tin.clone(),
            file_name: sent.submission_filename.clone(),
            form_type: Some("1601Cv2018".into()),
            period: Some("092026".into()),
            ticket: Some("ticket-1".into()),
            bir_received_at: Some(chrono::Utc::now().timestamp() + 120),
            ..letter("lent", "row-3", 6)
        });
        let (outcome, _) = later(&server, &db).await;
        let Outcome::Synced { matches, .. } = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(matches.confirmed, 1);
        let kept = db
            .lock()
            .unwrap()
            .get_1601c_draft(&sent.tin, sent.taxable_year, sent.month);
        assert_eq!(
            kept.unwrap().unwrap().status,
            crate::forms::FilingStatus::Confirmed
        );
    }

    #[tokio::test]
    async fn a_server_without_mail_is_read_as_before() {
        let mut server = Server::new();
        server.on = false;
        let db = database();
        let (outcome, asked) = check_with(&server, &db, Cause::Open, None).await;
        assert!(synced(&outcome), "{outcome:?}");
        assert_eq!(asked, ["boxes", "tins", "feed 0", "feed 2", "feed 4"]);
        assert!(!mail(&db).on && here(&db).is_empty());
        let (outcome, asked) = later(&server, &db).await;
        assert_eq!(
            (outcome, asked),
            (Outcome::NoWaitingReturn, vec!["boxes".into()])
        );

        // Mail that went off is hidden, and nothing of it is gone.
        server.on = true;
        later(&server, &db).await;
        assert_eq!(here(&db).len(), 5);
        server.on = false;
        later(&server, &db).await;
        assert!(here(&db).is_empty());
        let kept = db
            .lock()
            .unwrap()
            .account_confirmation(SERVER, ACCOUNT, "a");
        assert!(kept.unwrap().is_some());
    }

    #[tokio::test]
    async fn read_marks_go_out_first_and_the_server_s_list_comes_in_last() {
        let mut server = Server::new();
        server.unread = vec!["e", "d"];
        let db = database();
        check(&server, &db).await;
        assert_eq!(new(&db), ["e", "d"]);
        let unsent = |db: &Db| (db.lock().unwrap()).unsent_mail_marks(SERVER, ACCOUNT);

        (db.lock().unwrap())
            .mark_mail_read(SERVER, ACCOUNT, &["e".into()])
            .unwrap();
        server.fault = Some(("read", Fault::NoAnswer));
        assert_eq!(later(&server, &db).await.1, ["read e", "boxes"]);
        assert_eq!(new(&db), ["d"], "a mark that is not sent yet stays");
        assert_eq!(unsent(&db).unwrap(), ["e"]);

        server.fault = None;
        server.unread = vec!["f", "d"];
        server.letters.insert(0, letter("f", "row-1", 0));
        assert_eq!(
            later(&server, &db).await.1,
            ["read e", "boxes", "feed 0", "feed 2"]
        );
        assert_eq!(new(&db), ["f", "d"]);
        assert!(unsent(&db).unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_server_that_wants_a_pause_gets_it() {
        let mut server = Server::new();
        server.fault = Some(("boxes", Fault::TooMany));
        let db = database();
        let limited = check(&server, &db).await;
        assert_eq!(limited, (Outcome::NoWaitingReturn, vec!["boxes".into()]));
        let kept = mail(&db);
        assert!(kept.retry_after.is_some() && kept.failed_at.is_none());
        assert_eq!(later(&server, &db).await.1, [""; 0]);
        let resume = |db: &Db| {
            let db = db.lock().unwrap();
            db.change_account_mail(SERVER, ACCOUNT, |mail| mail.retry_after = None)
                .unwrap();
            let mut feed = (db.account_confirmation_feed_state(SERVER, ACCOUNT).unwrap())
                .unwrap_or_else(|| AccountConfirmationFeedState::new(SERVER, ACCOUNT));
            feed.retry_after_unix = None;
            db.save_account_confirmation_feed_state(&feed).unwrap();
        };
        resume(&db);

        // The letters have a limit of their own.
        server.fault = None;
        later(&server, &db).await;
        server.rows.push("row-3");
        server.letters.push(letter("z", "row-3", 7));
        server.fault = Some(("row-3", Fault::TooMany));
        let (outcome, asked) = later(&server, &db).await;
        assert!(
            matches!(outcome, Outcome::RateLimited { .. }),
            "{outcome:?}"
        );
        assert_eq!(asked, ["boxes", "row-3 0"]);
        assert_eq!(later(&server, &db).await.1, ["boxes"]);
        assert!(mail(&db).failed_at.is_none());
        server.fault = None;
        resume(&db);
        assert_eq!(later(&server, &db).await.1, ["boxes", "row-3 0"]);
    }

    #[tokio::test]
    async fn a_failed_try_deletes_nothing_and_the_next_one_can_come_at_once() {
        let mut server = Server::new();
        let db = database();
        check(&server, &db).await;
        let answered = mail(&db).checked_at;

        server.fault = Some(("boxes", Fault::NoAnswer));
        let (outcome, _) = later(&server, &db).await;
        assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
        let failed = mail(&db);
        assert!(failed.failed_at.is_some() && failed.on);
        assert_eq!((failed.checked_at, here(&db).len()), (answered, 5));

        server.fault = None;
        assert_eq!(check(&server, &db).await.1, ["boxes"]);
        assert_eq!(mail(&db).failed_at, None);

        // The boxes came, the letters did not.
        server.letters.insert(0, letter("f", "row-1", 0));
        server.fault = Some(("feed", Fault::NoAnswer));
        assert_eq!(later(&server, &db).await.1, ["boxes", "feed 0"]);
        assert!(mail(&db).failed_at.is_some());
    }

    #[tokio::test]
    async fn an_answer_that_comes_after_the_sign_out_is_not_kept() {
        let _turn = crate::session_epoch::test_turn();
        let before = crate::session_epoch::current();
        crate::account_session::cache_owner(None);
        let mut server = Server::new();
        server.ends_session = true;
        let db = database();
        let session = AccountConfirmationSessionBinding {
            owner: crate::account_session::cache_owner_with_generation().0,
            epoch: before,
        };
        let checked = check_with(&server, &db, Cause::Mail, Some(session)).await;
        crate::session_epoch::set(before);
        crate::account_session::reset_owner_cache_for_tests();
        assert_eq!(checked, (Outcome::SignedOut, vec!["boxes".into()]));
        assert_eq!(mail(&db), AccountMail::default());
    }

    #[test]
    fn a_check_is_due_after_ten_minutes_and_sooner_with_something_to_do() {
        const NOW: i64 = 1_796_900_000;
        let db = Database::open_in_memory_for_tests().unwrap();
        assert!(check_due(&db, false, NOW).unwrap(), "never asked");

        let walked = || AccountMail {
            on: true,
            boxes: Server::new().boxes().boxes,
            walked: vec!["row-1".into(), "row-2".into()],
            ..AccountMail::default()
        };
        let due = |wanted: bool, kept: AccountMail| {
            db.change_account_mail(SERVER, ACCOUNT, |mail| *mail = kept)
                .unwrap();
            check_due(&db, wanted, NOW).unwrap()
        };
        let asked = |seconds_ago: i64| AccountMail {
            asked_at: Some(NOW - seconds_ago),
            ..walked()
        };
        assert!(!due(false, asked(599)) && due(false, asked(600)));
        assert!(!due(true, asked(59)) && due(true, asked(60)));
        let unread_row = |seconds_ago| AccountMail {
            walked: vec!["row-1".into()],
            ..asked(seconds_ago)
        };
        assert!(!due(false, unread_row(59)) && due(false, unread_row(60)));
        let off = |seconds_ago| AccountMail {
            on: false,
            ..unread_row(seconds_ago)
        };
        assert!(!due(false, off(599)) && due(false, off(600)));

        let failed = |seconds_ago| AccountMail {
            failed_at: Some(NOW - seconds_ago),
            ..asked(5_000)
        };
        assert!(!due(false, failed(119)) && due(false, failed(120)));
        assert!(
            !due(true, failed(119)),
            "no connection comes back by asking"
        );

        let paused = |seconds| AccountMail {
            retry_after: Some(NOW + seconds),
            ..asked(600)
        };
        assert!(!due(false, paused(1)) && due(false, paused(0)));
        assert!(
            due(false, paused(LONGEST_PAUSE)),
            "from a clock that was wrong"
        );
        assert!(due(false, asked(-1)), "from a clock that was wrong");

        // A read mark goes out within the minute.
        db.store_mail_letters(SERVER, ACCOUNT, &[letter("a", "row-1", 1)])
            .unwrap();
        db.conn
            .execute("UPDATE account_confirmations SET is_new = 1", [])
            .unwrap();
        db.mark_mail_read(SERVER, ACCOUNT, &["a".into()]).unwrap();
        assert!(!due(false, asked(59)) && due(false, asked(60)));
    }
}
