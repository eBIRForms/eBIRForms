//! What this device keeps of Mail: the server's switch and boxes for each
//! account, which letters are new, and the read marks still to send. The
//! letters themselves are the rows of [`super::confirmations`].

use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use bir_submit::{MailBox, MailBoxes, TinKey};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};

use super::confirmations::{CONFIRMATION_COLUMNS, confirmation_from_row, insert_confirmation_with};
use super::{AccountConfirmation, Database, DbError};
use crate::mail::LETTER_DAYS;

/// One account's Mail on one server. Its times are Unix seconds.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AccountMail {
    /// The server's switch for this account, as it last said.
    pub on: bool,
    pub boxes: Vec<MailBox>,
    /// The rows whose letters were read from the newest to the oldest since
    /// Mail came on.
    pub walked: Vec<String>,
    /// The rows of the whole feed walk that is under way: `walked` at its end.
    pub walking: Option<Vec<String>>,
    /// The server's last complete answer.
    pub checked_at: Option<i64>,
    /// The last try that the server answered.
    pub asked_at: Option<i64>,
    /// The last try, when it failed.
    pub failed_at: Option<i64>,
    /// The server wants no question before this.
    pub retry_after: Option<i64>,
}

impl std::fmt::Debug for AccountMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountMail")
            .field("on", &self.on)
            .field("boxes", &self.boxes.len())
            .field("walked", &self.walked.len())
            .field("walking", &self.walking.as_ref().map(Vec::len))
            .field("checked_at", &self.checked_at)
            .field("asked_at", &self.asked_at)
            .field("failed_at", &self.failed_at)
            .field("retry_after", &self.retry_after)
            .finish()
    }
}

impl AccountMail {
    /// The account's own rows that have a box, each once.
    pub fn rows(&self) -> BTreeSet<&str> {
        (self.boxes.iter())
            .flat_map(|mail_box| &mail_box.branches)
            .map(|branch| branch.profile_id.as_str())
            .collect()
    }

    /// The rows whose older letters were never read.
    pub fn unwalked_rows(&self) -> Vec<String> {
        let walked: HashSet<&str> = self.walked.iter().map(String::as_str).collect();
        (self.rows().into_iter())
            .filter(|row| !walked.contains(row))
            .map(str::to_owned)
            .collect()
    }

    fn branches(&self) -> impl Iterator<Item = TinKey> {
        self.boxes.iter().flat_map(|mail_box| {
            (mail_box.branches.iter())
                .filter_map(|branch| TinKey::parse(&format!("{}{}", mail_box.tin, branch.code)))
        })
    }
}

/// A sent return that has no letter yet.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ReturnWithoutLetter {
    pub draft_id: i64,
    /// The name it was sent under.
    pub file_name: String,
    pub amended: bool,
    /// Unix seconds.
    pub sent_at: Option<i64>,
}

impl std::fmt::Debug for ReturnWithoutLetter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReturnWithoutLetter")
            .field("draft_id", &self.draft_id)
            .field("amended", &self.amended)
            .field("sent_at", &self.sent_at)
            .finish_non_exhaustive()
    }
}

/// All that Mail shows of one account.
#[derive(Clone, PartialEq, Eq)]
pub struct MailContents {
    pub mail: AccountMail,
    /// The letters of the boxes, the newest first.
    pub letters: Vec<AccountConfirmation>,
    /// The last sent first.
    pub waiting: Vec<ReturnWithoutLetter>,
}

impl MailContents {
    /// Another number when anything of it is another. It fits a JavaScript number.
    pub fn revision(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.mail.on, self.mail.unwalked_rows()).hash(&mut hasher);
        (self.mail.failed_at.is_some()).hash(&mut hasher);
        serde_json::to_string(&self.mail.boxes)
            .unwrap_or_default()
            .hash(&mut hasher);
        for letter in &self.letters {
            (&letter.id, &letter.profile_id, letter.is_new).hash(&mut hasher);
            (letter.raw_fetched_at.is_some(), letter.amended).hash(&mut hasher);
        }
        self.waiting.hash(&mut hasher);
        hasher.finish() >> 11
    }
}

/// A list of texts as the JSON that `json_each` reads.
fn json_list<T: serde::Serialize>(list: &[T]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".into())
}

fn oldest_day(now: i64) -> i64 {
    now - LETTER_DAYS * 24 * 60 * 60
}

fn mail_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AccountMail> {
    let list = |column: usize| -> rusqlite::Result<Option<Vec<String>>> {
        let text: Option<String> = row.get(column)?;
        Ok(text.map(|text| serde_json::from_str(&text).unwrap_or_default()))
    };
    Ok(AccountMail {
        on: row.get(0)?,
        boxes: serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or_default(),
        walked: list(2)?.unwrap_or_default(),
        walking: list(3)?,
        checked_at: row.get(4)?,
        asked_at: row.get(5)?,
        failed_at: row.get(6)?,
        retry_after: row.get(7)?,
    })
}

const MAIL_COLUMNS: &str = "is_on, boxes_json, walked_json, walking_json, checked_at, asked_at,
    failed_at, retry_after_unix";

fn read_mail(
    conn: &Connection,
    server_url: &str,
    account_key: &str,
) -> Result<AccountMail, DbError> {
    let mail = conn
        .query_row(
            &format!(
                "SELECT {MAIL_COLUMNS} FROM account_mail
                 WHERE server_url = ?1 AND account_key = ?2"
            ),
            params![server_url, account_key],
            mail_from_row,
        )
        .optional()?;
    Ok(mail.unwrap_or_default())
}

fn write_mail(
    conn: &Connection,
    server_url: &str,
    account_key: &str,
    mail: &AccountMail,
) -> Result<(), DbError> {
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO account_mail (server_url, account_key, {MAIL_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
        ),
        params![
            server_url,
            account_key,
            mail.on,
            json_list(&mail.boxes),
            json_list(&mail.walked),
            mail.walking.as_deref().map(json_list),
            mail.checked_at,
            mail.asked_at,
            mail.failed_at,
            mail.retry_after,
        ],
    )?;
    Ok(())
}

impl Database {
    pub fn account_mail(
        &self,
        server_url: &str,
        account_key: &str,
    ) -> Result<AccountMail, DbError> {
        read_mail(&self.conn, server_url, account_key)
    }

    /// Change what is kept of one account's Mail, in one commit.
    pub fn change_account_mail(
        &self,
        server_url: &str,
        account_key: &str,
        change: impl FnOnce(&mut AccountMail),
    ) -> Result<AccountMail, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut mail = read_mail(&tx, server_url, account_key)?;
        change(&mut mail);
        write_mail(&tx, server_url, account_key, &mail)?;
        tx.commit()?;
        Ok(mail)
    }

    /// Keep the server's answer; `None` says that Mail is off. Then all of it
    /// is only hidden. Letters leave this device after an answer with boxes
    /// alone: those of a row without a box and those past their days. A letter
    /// of the account's own that confirmed a return stays for that return, the
    /// page of which shows its mail.
    ///
    /// When Mail comes on, the feed is to be read from its newest to its
    /// oldest letter once more: until then no lent letter was in it.
    pub fn store_mail_answer(
        &self,
        server_url: &str,
        account_key: &str,
        answer: Option<&MailBoxes>,
        now: i64,
    ) -> Result<AccountMail, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut mail = AccountMail {
            on: answer.is_some(),
            checked_at: Some(now),
            asked_at: Some(now),
            failed_at: None,
            retry_after: None,
            ..read_mail(&tx, server_url, account_key)?
        };
        if let Some(answer) = answer {
            mail.boxes = answer.boxes.clone();
            let rows: Vec<String> = mail.rows().into_iter().map(str::to_owned).collect();
            mail.walked.retain(|row| rows.contains(row));
            tx.execute(
                "DELETE FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2
                   AND (received_at < ?3
                        OR profile_id NOT IN (SELECT value FROM json_each(?4)))
                   AND NOT (access = 'own' AND match_state = 'matched')",
                params![server_url, account_key, oldest_day(now), json_list(&rows)],
            )?;
            if mail.walked.is_empty() && mail.walking.is_none() && !rows.is_empty() {
                mail.walking = Some(rows);
                tx.execute(
                    "UPDATE account_confirmation_feed_state
                     SET newest_stored_at = NULL,
                         walk_in_progress = 0,
                         walk_cursor = NULL,
                         walk_floor_stored_at = NULL,
                         walk_max_stored_at = NULL,
                         walk_seen_cursors = '[]',
                         walk_cursor_failures = 0,
                         walk_unreadable_attempts = 0
                     WHERE server_url = ?1 AND account_key = ?2",
                    params![server_url, account_key],
                )?;
            }
        } else {
            mail.walked.clear();
            mail.walking = None;
        }
        write_mail(&tx, server_url, account_key, &mail)?;
        tx.commit()?;
        Ok(mail)
    }

    /// The feed was read to its end. If that was the whole walk Mail began
    /// with, the letters of its rows are all here.
    pub fn end_mail_walk(&self, server_url: &str, account_key: &str) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_mail SET walked_json = walking_json, walking_json = NULL
             WHERE server_url = ?1 AND account_key = ?2 AND walking_json IS NOT NULL",
            params![server_url, account_key],
        )?;
        Ok(())
    }

    /// Keep one page of one row's letters. The feed's own walk stays where it is.
    pub fn store_mail_letters(
        &self,
        server_url: &str,
        account_key: &str,
        letters: &[bir_submit::BirConfirmation],
    ) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        for letter in letters {
            insert_confirmation_with(&tx, server_url, account_key, letter)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether the server names an unread letter that is not here.
    pub fn mail_lacks_a_letter(
        &self,
        server_url: &str,
        account_key: &str,
        unread: &[String],
    ) -> Result<bool, DbError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM json_each(?3) WHERE value NOT IN (
                SELECT id FROM account_confirmations WHERE server_url = ?1 AND account_key = ?2))",
            params![server_url, account_key, json_list(unread)],
            |row| row.get(0),
        )?)
    }

    /// The server's list of unread letters is the truth for every letter it
    /// knew then, except where this device has a mark it did not send yet.
    pub fn apply_unread_mail(
        &self,
        server_url: &str,
        account_key: &str,
        answer: &MailBoxes,
    ) -> Result<(), DbError> {
        let (Some(unread), Some(newest)) = (&answer.unread, answer.newest_stored_at) else {
            return Ok(());
        };
        self.conn.execute(
            "UPDATE account_confirmations
             SET is_new = id IN (SELECT value FROM json_each(?3))
             WHERE server_url = ?1 AND account_key = ?2 AND stored_at <= ?4 AND read_unsent = 0
               AND is_new != (id IN (SELECT value FROM json_each(?3)))",
            params![server_url, account_key, json_list(unread), newest],
        )?;
        Ok(())
    }

    /// Read from now on, here; the account hears it with the next check.
    pub fn mark_mail_read(
        &self,
        server_url: &str,
        account_key: &str,
        ids: &[String],
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_confirmations SET is_new = 0, read_unsent = 1
             WHERE server_url = ?1 AND account_key = ?2 AND is_new = 1
               AND id IN (SELECT value FROM json_each(?3))",
            params![server_url, account_key, json_list(ids)],
        )?;
        Ok(())
    }

    /// The letters read here that the account has not heard of.
    pub fn unsent_mail_marks(
        &self,
        server_url: &str,
        account_key: &str,
    ) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM account_confirmations
             WHERE server_url = ?1 AND account_key = ?2 AND read_unsent = 1 ORDER BY id",
        )?;
        let ids = stmt.query_map(params![server_url, account_key], |row| row.get(0))?;
        ids.collect::<Result<_, _>>().map_err(DbError::from)
    }

    pub fn mail_marks_sent(
        &self,
        server_url: &str,
        account_key: &str,
        ids: &[String],
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_confirmations SET read_unsent = 0
             WHERE server_url = ?1 AND account_key = ?2
               AND id IN (SELECT value FROM json_each(?3))",
            params![server_url, account_key, json_list(ids)],
        )?;
        Ok(())
    }

    /// Whether the return with a letter's ticket is an amended one.
    pub fn note_mail_amended(
        &self,
        server_url: &str,
        account_key: &str,
        id: &str,
        amended: bool,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_confirmations SET amended = ?4
             WHERE server_url = ?1 AND account_key = ?2 AND id = ?3",
            params![server_url, account_key, id, amended],
        )?;
        Ok(())
    }

    /// What Mail shows of one account at `now`: nothing while it is off.
    pub fn mail_contents(
        &self,
        server_url: &str,
        account_key: &str,
        now: DateTime<Utc>,
    ) -> Result<MailContents, DbError> {
        let mail = self.account_mail(server_url, account_key)?;
        if !mail.on {
            return Ok(MailContents {
                mail,
                letters: Vec::new(),
                waiting: Vec::new(),
            });
        }
        let letters = {
            let rows: Vec<&str> = mail.rows().into_iter().collect();
            let mut stmt = self.conn.prepare(&format!(
                "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2 AND received_at >= ?3
                   AND profile_id IN (SELECT value FROM json_each(?4))
                 ORDER BY COALESCE(bir_received_at, received_at) DESC, stored_at DESC, id DESC"
            ))?;
            let letters = stmt.query_map(
                params![
                    server_url,
                    account_key,
                    oldest_day(now.timestamp()),
                    json_list(&rows)
                ],
                confirmation_from_row,
            )?;
            letters.collect::<Result<Vec<_>, _>>()?
        };
        let waiting = self.returns_without_letter(server_url, account_key, &mail, now)?;
        Ok(MailContents {
            mail,
            letters,
            waiting,
        })
    }

    /// The sent returns of the boxes' branches that wait for a letter as long
    /// as the app looks for one.
    fn returns_without_letter(
        &self,
        server_url: &str,
        account_key: &str,
        mail: &AccountMail,
        now: DateTime<Utc>,
    ) -> Result<Vec<ReturnWithoutLetter>, DbError> {
        let branches: HashSet<TinKey> = mail.branches().collect();
        let mut waiting = Vec::new();
        for sent in self.feed_path_sends(now)? {
            let here = TinKey::parse(&sent.summary.tin).is_some_and(|tin| branches.contains(&tin));
            if !here {
                continue;
            }
            // A letter without the BIR's time is here and confirms nothing.
            let has_letter: bool = self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2
                   AND matched_return_key = 'form_draft:' || ?3 AND ticket = ?4)",
                params![server_url, account_key, sent.summary.id, sent.ticket],
                |row| row.get(0),
            )?;
            if !has_letter {
                waiting.push(ReturnWithoutLetter {
                    draft_id: sent.summary.id,
                    file_name: sent.file_name,
                    amended: sent.amended,
                    sent_at: sent.sent_at.map(|time| time.timestamp()),
                });
            }
        }
        waiting.sort_by_key(|sent| std::cmp::Reverse((sent.sent_at, sent.draft_id)));
        Ok(waiting)
    }

    /// The Mail that was asked for last, and whether it has read marks to send.
    /// One database holds one sign-in at a time, so that is the account's own.
    pub(crate) fn last_asked_mail(&self) -> Result<Option<(AccountMail, bool)>, DbError> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {MAIL_COLUMNS}, EXISTS(
                        SELECT 1 FROM account_confirmations AS letter
                        WHERE letter.server_url = account_mail.server_url
                          AND letter.account_key = account_mail.account_key
                          AND letter.read_unsent = 1)
                     FROM account_mail
                     ORDER BY MAX(COALESCE(asked_at, 0), COALESCE(failed_at, 0)) DESC LIMIT 1"
                ),
                [],
                |row| Ok((mail_from_row(row)?, row.get(8)?)),
            )
            .optional()?)
    }

    /// The branches whose mail an account of this database reads. The boxes
    /// are searched for the digits of `root` before they are read, because a
    /// list of returns asks for each of its rows; an empty one is in them all.
    pub(super) fn branches_with_mail(&self, root: &str) -> Result<HashSet<TinKey>, DbError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {MAIL_COLUMNS} FROM account_mail
             WHERE is_on = 1 AND instr(replace(boxes_json, '-', ''), ?1) > 0"
        ))?;
        let mails = stmt
            .query_map([root], mail_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(mails.iter().flat_map(AccountMail::branches).collect())
    }

    /// Whether the letter for a send of `tin` comes to this account. After a
    /// send through a file grant it goes to the TIN's owner, who can let this
    /// account read the mail.
    pub fn letter_comes_here(&self, tin: &str, owner_only: bool) -> bool {
        !owner_only
            || TinKey::parse(tin).is_some_and(|tin| {
                self.branches_with_mail(tin.root())
                    .is_ok_and(|branches| branches.contains(&tin))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_submit::{BirConfirmation, MailAccess, MailBranch};
    use serde_json::json;

    const NOW: i64 = 1_796_900_000;
    const DAY: i64 = 24 * 60 * 60;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(NOW, 0).unwrap()
    }

    fn letter(id: &str, row: &str, received_at: i64) -> BirConfirmation {
        BirConfirmation {
            id: id.into(),
            profile_id: row.into(),
            tin: "000-123-453-00000".into(),
            file_name: Some("00012345300000-1601Cv2018-112026.xml".into()),
            form_type: Some("1601Cv2018".into()),
            period: Some("112026".into()),
            bir_received_at: Some(received_at - 60),
            received_at,
            stored_at: received_at + 1,
            size_bytes: 100,
            ticket: None,
            sent_through_share: false,
            access: MailAccess::Own,
            test: false,
            is_new: true,
        }
    }

    /// One box of `000-123-453` with these rows as branches 00000, 00001 and so on.
    fn boxes(rows: &[(&str, MailAccess)]) -> MailBoxes {
        let branches = (rows.iter().enumerate())
            .map(|(number, (row, access))| MailBranch {
                profile_id: (*row).into(),
                code: format!("{number:05}"),
                name: "Santos Bakery".into(),
                label: "Head office".into(),
                access: *access,
            })
            .collect();
        MailBoxes {
            boxes: vec![MailBox {
                tin: "000-123-453".into(),
                name: "Santos Bakery".into(),
                address: "000123453@buwiz.com".into(),
                test: false,
                branches,
            }],
            unread: Some(Vec::new()),
            newest_stored_at: None,
        }
    }

    fn database(letters: &[BirConfirmation]) -> Database {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.store_mail_letters("server", "account", letters).unwrap();
        db
    }

    fn answer(db: &Database, answer: Option<&MailBoxes>) -> AccountMail {
        db.store_mail_answer("server", "account", answer, NOW)
            .unwrap()
    }

    fn shown(db: &Database) -> Vec<String> {
        let contents = db.mail_contents("server", "account", now()).unwrap();
        contents.letters.into_iter().map(|row| row.id).collect()
    }

    fn kept(db: &Database, id: &str) -> bool {
        (db.account_confirmation("server", "account", id).unwrap()).is_some()
    }

    #[test]
    fn mail_that_is_switched_off_is_hidden_and_comes_back_as_it_was() {
        let db = database(&[letter("a", "row-1", NOW - DAY)]);
        assert_eq!(shown(&db), [""; 0]);
        answer(&db, Some(&boxes(&[("row-1", MailAccess::Own)])));
        assert_eq!(shown(&db), ["a"]);
        let off = answer(&db, None);
        assert!(!off.on && kept(&db, "a"));
        assert_eq!(shown(&db), [""; 0]);
        answer(&db, Some(&boxes(&[("row-1", MailAccess::Own)])));
        assert_eq!(shown(&db), ["a"]);
    }

    #[test]
    fn letters_leave_with_their_box_and_after_their_days() {
        let mut lent = letter("lent", "row-2", NOW - DAY);
        lent.access = MailAccess::Lent;
        let db = database(&[
            letter("own", "row-1", NOW - DAY),
            letter("old", "row-1", NOW - (LETTER_DAYS + 1) * DAY),
            letter("nearly old", "row-1", NOW - LETTER_DAYS * DAY),
            letter("gone", "row-3", NOW - DAY),
            lent,
        ]);
        let two = [("row-1", MailAccess::Own), ("row-2", MailAccess::Lent)];
        answer(&db, Some(&boxes(&two)));
        assert_eq!(shown(&db), ["own", "lent", "nearly old"]);
        assert!(!kept(&db, "old") && !kept(&db, "gone"));
        answer(&db, Some(&boxes(&two[..1])));
        assert!(!kept(&db, "lent") && kept(&db, "own"));
    }

    /// The page of a confirmed return is made from the letter's mail.
    #[test]
    fn an_own_letter_stays_for_the_return_it_confirmed() {
        let old = NOW - (LETTER_DAYS + 1) * DAY;
        let mut lent = letter("lent", "row-2", old);
        lent.access = MailAccess::Lent;
        let db = database(&[
            letter("own, old", "row-1", old),
            letter("own, no box", "row-3", NOW - DAY),
            lent,
        ]);
        for id in ["own, old", "own, no box", "lent"] {
            db.store_account_confirmation_raw("server", "account", id, b"mail")
                .unwrap();
            db.mark_account_confirmation("server", "account", id, "matched", Some(id), Some(7))
                .unwrap();
        }
        let two = [("row-1", MailAccess::Own), ("row-2", MailAccess::Lent)];
        answer(&db, Some(&boxes(&two)));
        assert_eq!(shown(&db), [""; 0]);
        for id in ["own, old", "own, no box"] {
            let mail = db.account_confirmation_raw("server", "account", id);
            assert_eq!(mail.unwrap().as_deref(), Some(b"mail".as_slice()), "{id}");
        }
        assert!(!kept(&db, "lent"));
    }

    #[test]
    fn the_newest_letter_stands_first_by_the_day_the_bir_got_the_return() {
        let mut late = letter("came late", "row-1", NOW - DAY);
        late.bir_received_at = Some(NOW - 9 * DAY);
        let mut plain = letter("no time", "row-1", NOW - 5 * DAY);
        plain.bir_received_at = None;
        let db = database(&[late, letter("middle", "row-1", NOW - 3 * DAY), plain]);
        answer(&db, Some(&boxes(&[("row-1", MailAccess::Own)])));
        assert_eq!(shown(&db), ["middle", "no time", "came late"]);
    }

    #[test]
    fn the_whole_feed_is_read_once_each_time_mail_comes_on() {
        let db = database(&[]);
        let mut feed = crate::db::AccountConfirmationFeedState::new("server", "account");
        feed.newest_stored_at = Some(NOW);
        feed.walk_in_progress = true;
        feed.walk_cursor = Some("half way".into());
        let position = |db: &Database| {
            let feed = db.account_confirmation_feed_state("server", "account");
            let feed = feed.unwrap().unwrap();
            (feed.newest_stored_at, feed.walk_in_progress)
        };
        let one = [("row-1", MailAccess::Own)];
        for _ in 0..2 {
            db.save_account_confirmation_feed_state(&feed).unwrap();
            let mail = answer(&db, Some(&boxes(&one)));
            assert_eq!(mail.walking.as_deref(), Some(&["row-1".to_owned()][..]));
            assert_eq!(mail.unwalked_rows(), ["row-1"]);
            assert_eq!(position(&db), (None, false));
            // The walk goes on over the next answers and does not begin again.
            db.save_account_confirmation_feed_state(&feed).unwrap();
            answer(&db, Some(&boxes(&one)));
            assert_eq!(position(&db), (Some(NOW), true));
            db.end_mail_walk("server", "account").unwrap();
            // A new row alone is unread; the row that went away is forgotten.
            let mail = answer(&db, Some(&boxes(&[one[0], ("row-2", MailAccess::Lent)])));
            assert_eq!(
                (mail.unwalked_rows(), mail.walking),
                (vec!["row-2".into()], None)
            );
            assert_eq!(position(&db), (Some(NOW), true));
            answer(&db, None);
        }
    }

    #[test]
    fn a_read_mark_that_was_not_sent_yet_wins_over_the_server_s_list() {
        let db = database(&[
            letter("a", "row-1", NOW - 3 * DAY),
            letter("b", "row-1", NOW - 2 * DAY),
            letter("c", "row-1", NOW - DAY),
        ]);
        let new = |db: &Database| -> Vec<String> {
            let contents = db.mail_contents("server", "account", now()).unwrap();
            let new = contents.letters.into_iter().filter(|row| row.is_new);
            new.map(|row| row.id).collect()
        };
        let mut said = boxes(&[("row-1", MailAccess::Own)]);
        answer(&db, Some(&said));
        db.mark_mail_read("server", "account", &["a".into(), "elsewhere".into()])
            .unwrap();
        assert_eq!(db.unsent_mail_marks("server", "account").unwrap(), ["a"]);

        // The server still calls "a" unread, says "b" was read on another
        // device, and answered before "c" came in.
        said.unread = Some(vec!["a".into()]);
        said.newest_stored_at = Some(NOW - 2 * DAY + 1);
        db.apply_unread_mail("server", "account", &said).unwrap();
        assert_eq!(new(&db), ["c"]);
        assert!(!(db.mail_lacks_a_letter("server", "account", &["a".into()])).unwrap());
        assert!((db.mail_lacks_a_letter("server", "account", &["z".into()])).unwrap());

        db.mail_marks_sent("server", "account", &["a".into()])
            .unwrap();
        assert_eq!(db.unsent_mail_marks("server", "account").unwrap(), [""; 0]);
        db.apply_unread_mail("server", "account", &said).unwrap();
        assert_eq!(new(&db), ["c", "a"]);

        // A server that does not say leaves the marks alone.
        said.unread = None;
        db.apply_unread_mail("server", "account", &said).unwrap();
        assert_eq!(new(&db), ["c", "a"]);
    }

    fn sent_return(db: &Database, tin: &str, period: u32, changes: serde_json::Value) -> i64 {
        let mut data = json!({
            "submission_filename":
                format!("{tin}-1601Cv2018-{period:02}2026#{}@buwiz.com#.xml", &tin[..9]),
            "submitted_at": DateTime::from_timestamp(NOW - i64::from(period) * DAY, 0)
                .unwrap()
                .to_rfc3339(),
            "relay_ticket_jti": format!("ticket-{period}"),
        });
        for (key, value) in changes.as_object().unwrap() {
            data[key] = value.clone();
        }
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES (?1, '1601C', 2026, ?2, ?3, 'Submitted', ?4)",
                params![tin, period, format!("M{period:02}"), data.to_string()],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    #[test]
    fn a_return_without_a_letter_is_of_a_branch_with_a_box() {
        let db = database(&[letter("no time", "row-1", NOW - DAY)]);
        let own = sent_return(&db, "00012345300000", 1, json!({}));
        let shared = json!({"confirmation_owner_only": true, "is_amended": true});
        let lent = sent_return(&db, "00012345300001", 2, shared.clone());
        sent_return(&db, "00012345300002", 3, json!({}));
        sent_return(&db, "00022211100000", 4, shared);
        sent_return(&db, "00012345300000", 5, json!({"submitted_dry_run": true}));
        sent_return(
            &db,
            "00012345300000",
            6,
            json!({"submission_filename": "00012345300000-1601Cv2018-062026#a@example.com#.xml"}),
        );
        sent_return(&db, "00012345300000", 45, json!({}));
        // Its letter is here, but says no time and confirms nothing.
        let timeless = sent_return(&db, "00012345300000", 7, json!({}));
        db.conn
            .execute("UPDATE account_confirmations SET ticket = 'ticket-7'", [])
            .unwrap();
        db.mark_account_confirmation(
            "server",
            "account",
            "no time",
            "missing_time",
            Some(&format!("form_draft:{timeless}")),
            None,
        )
        .unwrap();

        let awaiting = |db: &Database| -> Vec<i64> {
            let rows = db.returns_awaiting_account_confirmation(now()).unwrap();
            rows.into_iter().map(|row| row.id).collect()
        };
        assert!(!awaiting(&db).contains(&lent));
        assert!(!db.letter_comes_here("00012345300001", true));
        assert!(db.letter_comes_here("00012345300001", false));

        let two = [("row-1", MailAccess::Own), ("row-2", MailAccess::Lent)];
        answer(&db, Some(&boxes(&two)));
        assert!(awaiting(&db).contains(&lent) && awaiting(&db).contains(&own));
        assert!(db.letter_comes_here("000-123-453-00001", true));
        assert!(!db.letter_comes_here("00012345300002", true));
        assert!(!db.letter_comes_here("00022211100000", true));
        let contents = db.mail_contents("server", "account", now()).unwrap();
        assert_eq!(
            contents.waiting,
            [
                ReturnWithoutLetter {
                    draft_id: own,
                    file_name: "00012345300000-1601Cv2018-012026#000123453@buwiz.com#.xml".into(),
                    amended: false,
                    sent_at: Some(NOW - DAY),
                },
                ReturnWithoutLetter {
                    draft_id: lent,
                    file_name: "00012345300001-1601Cv2018-022026#000123453@buwiz.com#.xml".into(),
                    amended: true,
                    sent_at: Some(NOW - 2 * DAY),
                },
            ]
        );

        answer(&db, None);
        assert!(!awaiting(&db).contains(&lent) && awaiting(&db).contains(&own));
        let contents = db.mail_contents("server", "account", now()).unwrap();
        assert!(contents.waiting.is_empty());
    }

    #[test]
    fn the_revision_moves_with_everything_that_mail_shows() {
        let db = database(&[letter("a", "row-1", NOW - DAY)]);
        let one = boxes(&[("row-1", MailAccess::Own)]);
        let revision = |db: &Database| {
            let contents = db.mail_contents("server", "account", now()).unwrap();
            contents.revision()
        };
        let mut seen = vec![revision(&db)];
        let mut moved = |db: &Database, what: &str| {
            let now = revision(db);
            assert!(!seen.contains(&now), "{what} did not move it");
            assert!(now < 1 << 53);
            seen.push(now);
        };
        answer(&db, Some(&one));
        moved(&db, "the switch");
        db.end_mail_walk("server", "account").unwrap();
        moved(&db, "the end of the first walk");
        db.store_mail_letters("server", "account", &[letter("b", "row-1", NOW)])
            .unwrap();
        moved(&db, "a letter");
        db.mark_mail_read("server", "account", &["a".into()])
            .unwrap();
        moved(&db, "a read mark");
        db.store_account_confirmation_raw("server", "account", "a", b"mail")
            .unwrap();
        moved(&db, "a letter's text");
        db.note_mail_amended("server", "account", "a", true)
            .unwrap();
        moved(&db, "an amended return");
        sent_return(&db, "00012345300000", 1, json!({}));
        moved(&db, "a return without a letter");
        db.change_account_mail("server", "account", |mail| mail.failed_at = Some(NOW))
            .unwrap();
        moved(&db, "a try that failed");
        let before = revision(&db);
        db.change_account_mail("server", "account", |mail| mail.asked_at = Some(NOW + 1))
            .unwrap();
        assert_eq!(revision(&db), before);
    }
}
