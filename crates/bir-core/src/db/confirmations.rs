//! Account-server confirmation feed state and cached confirmation rows.

use bir_submit::MailAccess;
use rusqlite::{OptionalExtension, params};

use super::{Database, DbError};

/// The durable position of one account's feed walk on one server.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountConfirmationFeedState {
    pub server_url: String,
    pub account_key: String,
    /// Newest `stored_at` completed before the current walk.
    pub newest_stored_at: Option<i64>,
    pub last_completed_at: Option<String>,
    pub walk_in_progress: bool,
    /// The server's opaque next-page cursor for an interrupted walk.
    pub walk_cursor: Option<String>,
    /// The stop floor of the interrupted walk, when it is an incremental one.
    pub walk_floor_stored_at: Option<i64>,
    /// The newest item already seen in the interrupted walk.
    pub walk_max_stored_at: Option<i64>,
    /// Every cursor this walk has already been given, kept across checks so
    /// a server cycle longer than one check's page cap still ends.
    pub walk_seen_cursors: Vec<String>,
    /// Consecutive page-read failures on the walk's stored cursor. A page
    /// read that succeeds resets it; a rate limit does not count.
    pub walk_cursor_failures: u32,
    /// Consecutive reads of this page that carried unreadable items. The
    /// walk holds the page only until this reaches its small retry bound.
    pub walk_unreadable_attempts: u32,
    pub retry_after_unix: Option<i64>,
}

impl AccountConfirmationFeedState {
    pub fn new(server_url: &str, account_key: &str) -> Self {
        Self {
            server_url: server_url.to_owned(),
            account_key: account_key.to_owned(),
            newest_stored_at: None,
            last_completed_at: None,
            walk_in_progress: false,
            walk_cursor: None,
            walk_floor_stored_at: None,
            walk_max_stored_at: None,
            walk_seen_cursors: Vec::new(),
            walk_cursor_failures: 0,
            walk_unreadable_attempts: 0,
            retry_after_unix: None,
        }
    }
}

impl std::fmt::Debug for AccountConfirmationFeedState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountConfirmationFeedState")
            .field("newest_stored_at", &self.newest_stored_at)
            .field("walk_in_progress", &self.walk_in_progress)
            .field("walk_floor_stored_at", &self.walk_floor_stored_at)
            .field("walk_max_stored_at", &self.walk_max_stored_at)
            .field("walk_seen_cursors", &self.walk_seen_cursors.len())
            .field("walk_cursor_failures", &self.walk_cursor_failures)
            .field("walk_unreadable_attempts", &self.walk_unreadable_attempts)
            .field("retry_after_unix", &self.retry_after_unix)
            .finish_non_exhaustive()
    }
}

/// One cached feed item. Raw mail is deliberately not part of this metadata
/// row: it is read only when a person opens the confirmation or prints the
/// return it confirmed.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountConfirmation {
    pub server_url: String,
    pub account_key: String,
    pub id: String,
    pub profile_id: String,
    pub tin: String,
    pub file_name: Option<String>,
    pub form_type: Option<String>,
    pub period: Option<String>,
    pub bir_received_at: Option<i64>,
    pub received_at: i64,
    pub stored_at: i64,
    pub size_bytes: i64,
    pub ticket: Option<String>,
    pub sent_through_share: bool,
    pub match_state: String,
    pub matched_return_key: Option<String>,
    pub receipt_id: Option<i64>,
    pub raw_fetched_at: Option<String>,
    /// The account's own letter, or one that another account lets it read.
    pub access: bir_submit::MailAccess,
    /// A letter of a test TIN. It is not from the BIR and confirms nothing.
    pub test: bool,
    pub is_new: bool,
    /// Whether the return here with this ticket is an amended one; `None`
    /// while no return here has it.
    pub amended: Option<bool>,
}

impl std::fmt::Debug for AccountConfirmation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountConfirmation")
            .field("id", &self.id)
            .field("form_type", &self.form_type)
            .field("period", &self.period)
            .field("stored_at", &self.stored_at)
            .field("match_state", &self.match_state)
            .field("sent_through_share", &self.sent_through_share)
            .finish_non_exhaustive()
    }
}

fn state_from_row(
    row: &rusqlite::Row<'_>,
) -> Result<AccountConfirmationFeedState, rusqlite::Error> {
    Ok(AccountConfirmationFeedState {
        server_url: row.get(0)?,
        account_key: row.get(1)?,
        newest_stored_at: row.get(2)?,
        last_completed_at: row.get(3)?,
        walk_in_progress: row.get::<_, i64>(4)? != 0,
        walk_cursor: row.get(5)?,
        walk_floor_stored_at: row.get(6)?,
        walk_max_stored_at: row.get(7)?,
        walk_seen_cursors: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
        walk_cursor_failures: row.get::<_, i64>(9)? as u32,
        walk_unreadable_attempts: row.get::<_, i64>(10)? as u32,
        retry_after_unix: row.get(11)?,
    })
}

pub(super) fn confirmation_from_row(
    row: &rusqlite::Row<'_>,
) -> Result<AccountConfirmation, rusqlite::Error> {
    Ok(AccountConfirmation {
        server_url: row.get(0)?,
        account_key: row.get(1)?,
        id: row.get(2)?,
        profile_id: row.get(3)?,
        tin: row.get(4)?,
        file_name: row.get(5)?,
        form_type: row.get(6)?,
        period: row.get(7)?,
        bir_received_at: row.get(8)?,
        received_at: row.get(9)?,
        stored_at: row.get(10)?,
        size_bytes: row.get(11)?,
        ticket: row.get(12)?,
        sent_through_share: row.get::<_, i64>(13)? != 0,
        match_state: row.get(14)?,
        matched_return_key: row.get(15)?,
        receipt_id: row.get(16)?,
        raw_fetched_at: row.get(17)?,
        access: if row.get::<_, String>(18)? == MailAccess::Lent.as_str() {
            MailAccess::Lent
        } else {
            MailAccess::Own
        },
        test: row.get(19)?,
        is_new: row.get(20)?,
        amended: row.get(21)?,
    })
}

pub(super) const CONFIRMATION_COLUMNS: &str = "server_url, account_key, id, profile_id, tin,
    file_name, form_type, period, bir_received_at, received_at, stored_at, size_bytes, ticket,
    sent_through_share, match_state, matched_return_key, receipt_id, raw_fetched_at,
    access, test, is_new, amended";

/// One relay send that waits for the account feed's confirmation. `return_key`
/// is its durable key inside this database: the stored return's, or that of the
/// kept original when the return was amended before the confirmation came.
#[derive(Clone, PartialEq, Eq)]
pub struct SubmittedRelayDraft {
    pub return_key: String,
    /// The stored return; `None` for a kept original.
    pub draft_id: Option<i64>,
    pub tin: String,
    pub form_code: String,
    pub taxable_year: u16,
    pub quarter: Option<i64>,
    pub period_key: Option<String>,
    pub submission_filename: Option<String>,
    pub relay_ticket_jti: String,
    pub submitted_dry_run: bool,
    pub is_amended: bool,
}

impl std::fmt::Debug for SubmittedRelayDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubmittedRelayDraft")
            .field("return_key", &self.return_key)
            .field("form_code", &self.form_code)
            .field("taxable_year", &self.taxable_year)
            .field("submitted_dry_run", &self.submitted_dry_run)
            .finish_non_exhaustive()
    }
}

fn json_text<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            value
                .get("lifecycle")
                .and_then(|lifecycle| lifecycle.get(key))
                .and_then(serde_json::Value::as_str)
        })
        .filter(|text| !text.is_empty())
}

pub(super) fn json_bool(value: &serde_json::Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(serde_json::Value::as_bool)
        .or_else(|| {
            value
                .get("lifecycle")
                .and_then(|lifecycle| lifecycle.get(key))
                .and_then(serde_json::Value::as_bool)
        })
        .unwrap_or(false)
}

/// The payload of the compact receipt the client verified before the worker
/// stored it. This is the upgrade path for rows written before plaintext
/// `relay_ticket_jti` existed; no signature decision is made here.
fn jti_from_stored_receipt(compact: &str) -> Option<String> {
    let payload = compact.split('.').nth(1)?;
    let bytes = data_encoding::BASE64URL_NOPAD
        .decode(payload.as_bytes())
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("jti")
        .and_then(serde_json::Value::as_str)
        .filter(|jti| !jti.is_empty())
        .map(str::to_owned)
}

fn save_state_with(
    conn: &rusqlite::Connection,
    state: &AccountConfirmationFeedState,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT OR REPLACE INTO account_confirmation_feed_state
            (server_url, account_key, newest_stored_at, last_completed_at,
             walk_in_progress, walk_cursor, walk_floor_stored_at,
             walk_max_stored_at, walk_seen_cursors, walk_cursor_failures,
             walk_unreadable_attempts, retry_after_unix, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            state.server_url,
            state.account_key,
            state.newest_stored_at,
            state.last_completed_at,
            state.walk_in_progress as i64,
            state.walk_cursor,
            state.walk_floor_stored_at,
            state.walk_max_stored_at,
            serde_json::to_string(&state.walk_seen_cursors).unwrap_or_else(|_| "[]".into()),
            state.walk_cursor_failures as i64,
            state.walk_unreadable_attempts as i64,
            state.retry_after_unix,
            chrono::Utc::now().to_rfc3339(),
        ],
    )?;
    Ok(())
}

/// Store a letter; the answer is whether it is a new one here. Of a letter that
/// is here already only its place in the account can change (the TIN came to
/// this account, or its mail is lent now). Its match, its mail and its read
/// mark stay.
pub(super) fn insert_confirmation_with(
    conn: &rusqlite::Connection,
    server_url: &str,
    account_key: &str,
    item: &bir_submit::BirConfirmation,
) -> Result<bool, rusqlite::Error> {
    // A lent letter with a ticket is this account's own send through a share.
    let sent_here = item.access == MailAccess::Lent && item.ticket.is_some();
    let match_state = if item.sent_through_share && !sent_here {
        "shared"
    } else if item.ticket.is_none() {
        "unmatched"
    } else {
        "pending"
    };
    let changes = conn.execute(
        "INSERT OR IGNORE INTO account_confirmations
            (server_url, account_key, id, profile_id, tin, file_name, form_type,
             period, bir_received_at, received_at, stored_at, size_bytes, ticket,
             sent_through_share, match_state, access, test, is_new)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
             ?18)",
        params![
            server_url,
            account_key,
            item.id,
            item.profile_id,
            item.tin,
            item.file_name,
            item.form_type,
            item.period,
            item.bir_received_at,
            item.received_at,
            item.stored_at,
            item.size_bytes as i64,
            item.ticket,
            item.sent_through_share as i64,
            match_state,
            item.access.as_str(),
            item.test,
            item.is_new,
        ],
    )?;
    if changes == 0 {
        conn.execute(
            "UPDATE account_confirmations SET profile_id = ?4, access = ?5, test = ?6
             WHERE server_url = ?1 AND account_key = ?2 AND id = ?3",
            params![
                server_url,
                account_key,
                item.id,
                item.profile_id,
                item.access.as_str(),
                item.test,
            ],
        )?;
    }
    Ok(changes > 0)
}

impl Database {
    /// Every waiting relay send, keyed by the plaintext jti written at send
    /// completion or by the already verified receipt payload on older rows.
    /// An original that was amended before its confirmation came waits too: its
    /// kept copy is the whole stored row of then.
    pub fn submitted_relay_drafts(&self) -> Result<Vec<SubmittedRelayDraft>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT 'form_draft:' || id, id, tin, form_code, taxable_year, quarter, period_key,
                    data_json
             FROM form_drafts
             WHERE status IN ('Submitted', 'Filed')
             UNION ALL
             SELECT 'amendment_snapshot:' || id, NULL, tin, form_code, taxable_year, NULL,
                    period_key, draft_json
             FROM amendment_snapshots
             WHERE status_at_revert IN ('Submitted', 'Filed')",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?;
        let mut drafts = Vec::new();
        for row in rows {
            let (return_key, draft_id, tin, form_code, year, quarter, period_key, data_json) = row?;
            let Ok(data) = serde_json::from_str::<serde_json::Value>(&data_json) else {
                continue;
            };
            let jti = json_text(&data, "relay_ticket_jti")
                .map(str::to_owned)
                .or_else(|| json_text(&data, "relay_receipt").and_then(jti_from_stored_receipt));
            let Some(jti) = jti else {
                continue;
            };
            drafts.push(SubmittedRelayDraft {
                return_key,
                draft_id,
                tin,
                form_code,
                taxable_year: year as u16,
                quarter,
                period_key,
                submission_filename: json_text(&data, "submission_filename").map(str::to_owned),
                relay_ticket_jti: jti,
                submitted_dry_run: json_bool(&data, "submitted_dry_run"),
                is_amended: json_bool(&data, "is_amended"),
            });
        }
        Ok(drafts)
    }

    pub fn account_confirmation_feed_state(
        &self,
        server_url: &str,
        account_key: &str,
    ) -> Result<Option<AccountConfirmationFeedState>, DbError> {
        self.conn
            .query_row(
                "SELECT server_url, account_key, newest_stored_at, last_completed_at,
                        walk_in_progress, walk_cursor, walk_floor_stored_at,
                        walk_max_stored_at, walk_seen_cursors,
                        walk_cursor_failures, walk_unreadable_attempts,
                        retry_after_unix
                 FROM account_confirmation_feed_state
                 WHERE server_url = ?1 AND account_key = ?2",
                params![server_url, account_key],
                state_from_row,
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Whether any account feed walk on this device was interrupted and still
    /// has pages to read. One room holds one sign-in at a time, so this is the
    /// scheduler's cheap whole-room fact.
    pub fn account_confirmation_walk_in_progress(&self) -> Result<bool, DbError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_confirmation_feed_state WHERE walk_in_progress != 0)",
            [],
            |row| row.get::<_, i64>(0),
        )? != 0)
    }

    /// Sign-out ends the account session that owns every feed walk, so no
    /// interrupted cursor is resumed by a later sign-in of the same account.
    pub fn clear_account_confirmation_walks(&self) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_confirmation_feed_state
             SET walk_in_progress = 0,
                 walk_cursor = NULL,
                 walk_floor_stored_at = NULL,
                 walk_max_stored_at = NULL,
                 walk_seen_cursors = '[]',
                 walk_cursor_failures = 0,
                 walk_unreadable_attempts = 0
             WHERE walk_in_progress != 0",
            [],
        )?;
        Ok(())
    }

    pub fn save_account_confirmation_feed_state(
        &self,
        state: &AccountConfirmationFeedState,
    ) -> Result<(), DbError> {
        save_state_with(&self.conn, state)?;
        Ok(())
    }

    /// Store one fetched page and the walk position after it in one commit.
    /// A crash lands before or after the page, never between the rows and the cursor.
    pub fn store_account_confirmation_page(
        &self,
        state: &AccountConfirmationFeedState,
        items: &[bir_submit::BirConfirmation],
    ) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        for item in items {
            insert_confirmation_with(&tx, &state.server_url, &state.account_key, item)?;
        }
        save_state_with(&tx, state)?;
        tx.commit()?;
        Ok(())
    }

    /// Cache a feed item; false when it is here already.
    pub fn insert_account_confirmation(
        &self,
        server_url: &str,
        account_key: &str,
        item: &bir_submit::BirConfirmation,
    ) -> Result<bool, DbError> {
        insert_confirmation_with(&self.conn, server_url, account_key, item).map_err(DbError::from)
    }

    pub fn account_confirmation(
        &self,
        server_url: &str,
        account_key: &str,
        id: &str,
    ) -> Result<Option<AccountConfirmation>, DbError> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                     WHERE server_url = ?1 AND account_key = ?2 AND id = ?3"
                ),
                params![server_url, account_key, id],
                confirmation_from_row,
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Ticketed rows that may still match a local send. `unmatched` is
    /// deliberately retried: a confirmation can be read before the local send's
    /// own commit is visible to the matcher.
    pub fn account_confirmations_for_match(
        &self,
        server_url: &str,
        account_key: &str,
    ) -> Result<Vec<AccountConfirmation>, DbError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2
                   AND ticket IS NOT NULL AND match_state IN ('pending', 'unmatched')
                   AND test = 0
                 ORDER BY stored_at DESC"
        ))?;
        let rows = stmt.query_map(params![server_url, account_key], confirmation_from_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
    }

    /// The account's own letters that confirmed no return here. A lent letter
    /// is another person's, and a test letter is for no return.
    pub fn list_unmatched_account_confirmations(
        &self,
        server_url: &str,
        account_key: &str,
    ) -> Result<Vec<AccountConfirmation>, DbError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2
                   AND match_state IN ('unmatched', 'shared')
                   AND access = 'own' AND test = 0
                 ORDER BY stored_at DESC"
        ))?;
        let rows = stmt.query_map(params![server_url, account_key], confirmation_from_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DbError::from)
    }

    pub fn account_confirmation_for_return(
        &self,
        server_url: &str,
        account_key: &str,
        return_key: &str,
    ) -> Result<Option<AccountConfirmation>, DbError> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                     WHERE server_url = ?1 AND account_key = ?2 AND matched_return_key = ?3
                     ORDER BY stored_at DESC LIMIT 1"
                ),
                params![server_url, account_key, return_key],
                confirmation_from_row,
            )
            .optional()
            .map_err(DbError::from)
    }

    /// The confirmation of a kept original: its own when it came after the
    /// amendment, else the one with the receipt that confirmed it before.
    pub fn account_confirmation_for_original(
        &self,
        server_url: &str,
        account_key: &str,
        original: &super::AmendmentSnapshot,
    ) -> Result<Option<AccountConfirmation>, DbError> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {CONFIRMATION_COLUMNS} FROM account_confirmations
                     WHERE server_url = ?1 AND account_key = ?2
                       AND (matched_return_key = 'amendment_snapshot:' || ?3 OR receipt_id = ?4)
                     ORDER BY stored_at DESC LIMIT 1"
                ),
                params![server_url, account_key, original.id, original.receipt_id],
                confirmation_from_row,
            )
            .optional()
            .map_err(DbError::from)
    }

    pub fn mark_account_confirmation(
        &self,
        server_url: &str,
        account_key: &str,
        id: &str,
        match_state: &str,
        matched_return_key: Option<&str>,
        receipt_id: Option<i64>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE account_confirmations
             SET match_state = ?4, matched_return_key = ?5, receipt_id = ?6, updated_at = ?7
             WHERE server_url = ?1 AND account_key = ?2 AND id = ?3",
            params![
                server_url,
                account_key,
                id,
                match_state,
                matched_return_key,
                receipt_id,
                chrono::Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// The exact raw bytes, when they have been opened and kept.
    pub fn account_confirmation_raw(
        &self,
        server_url: &str,
        account_key: &str,
        id: &str,
    ) -> Result<Option<Vec<u8>>, DbError> {
        self.conn
            .query_row(
                "SELECT raw_mail FROM account_confirmations
                 WHERE server_url = ?1 AND account_key = ?2 AND id = ?3",
                params![server_url, account_key, id],
                |row| row.get(0),
            )
            .optional()
            .map(|value: Option<Option<Vec<u8>>>| value.flatten())
            .map_err(DbError::from)
    }

    /// The raw mail behind one receipt row, when it has been opened and kept.
    /// A receipt confirmed through the account feed carries no mail of its own.
    pub fn account_confirmation_raw_for_receipt(
        &self,
        receipt_id: i64,
    ) -> Result<Option<Vec<u8>>, DbError> {
        self.conn
            .query_row(
                "SELECT raw_mail FROM account_confirmations
                 WHERE receipt_id = ?1 AND raw_mail IS NOT NULL
                 ORDER BY stored_at DESC LIMIT 1",
                params![receipt_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Store the first fetched copy. A stored copy is never overwritten; the
    /// answer is whether this write stored it.
    pub fn store_account_confirmation_raw(
        &self,
        server_url: &str,
        account_key: &str,
        id: &str,
        raw: &[u8],
    ) -> Result<bool, DbError> {
        let changes = self.conn.execute(
            "UPDATE account_confirmations
             SET raw_mail = ?4, raw_fetched_at = ?5, updated_at = ?5
             WHERE server_url = ?1 AND account_key = ?2 AND id = ?3 AND raw_mail IS NULL",
            params![
                server_url,
                account_key,
                id,
                raw,
                chrono::Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(changes > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, stored_at: i64, ticket: Option<&str>) -> bir_submit::BirConfirmation {
        bir_submit::BirConfirmation {
            id: id.into(),
            profile_id: "p1".into(),
            tin: "12345678900000".into(),
            file_name: Some("f.xml".into()),
            form_type: Some("2551Qv2018".into()),
            period: Some("2026Q1".into()),
            bir_received_at: Some(stored_at - 60),
            received_at: stored_at - 30,
            stored_at,
            size_bytes: 1200,
            ticket: ticket.map(str::to_owned),
            sent_through_share: false,
            access: bir_submit::MailAccess::Own,
            test: false,
            is_new: false,
        }
    }

    #[test]
    fn confirmation_rows_keep_their_first_copy_and_raw_is_written_once() {
        let db = Database::open_in_memory_for_tests().unwrap();
        assert!(
            db.insert_account_confirmation("server", "account", &item("c1", 100, Some("jti")))
                .unwrap()
        );
        let mut changed = item("c1", 100, Some("jti"));
        changed.form_type = Some("changed".into());
        changed.profile_id = "another-row".into();
        changed.access = MailAccess::Lent;
        changed.is_new = true;
        assert!(
            !db.insert_account_confirmation("server", "account", &changed)
                .unwrap()
        );
        let stored = db
            .account_confirmation("server", "account", "c1")
            .unwrap()
            .unwrap();
        assert_eq!(stored.form_type.as_deref(), Some("2551Qv2018"));
        assert_eq!(stored.match_state, "pending");
        assert_eq!(stored.profile_id, "another-row");
        assert_eq!((stored.access, stored.is_new), (MailAccess::Lent, false));
        assert!(
            db.store_account_confirmation_raw("server", "account", "c1", b"first")
                .unwrap()
        );
        assert!(
            !db.store_account_confirmation_raw("server", "account", "c1", b"second")
                .unwrap()
        );
        assert_eq!(
            db.account_confirmation_raw("server", "account", "c1")
                .unwrap()
                .as_deref(),
            Some(b"first".as_slice())
        );
    }

    #[test]
    fn a_receipt_finds_the_raw_mail_of_its_own_confirmation_only() {
        let db = Database::open_in_memory_for_tests().unwrap();
        for (id, receipt_id) in [("c1", 7), ("c2", 8)] {
            db.insert_account_confirmation("server", "account", &item(id, 100, Some(id)))
                .unwrap();
            db.mark_account_confirmation(
                "server",
                "account",
                id,
                "matched",
                None,
                Some(receipt_id),
            )
            .unwrap();
        }
        assert_eq!(db.account_confirmation_raw_for_receipt(8).unwrap(), None);
        db.store_account_confirmation_raw("server", "account", "c2", b"mail")
            .unwrap();
        assert_eq!(
            db.account_confirmation_raw_for_receipt(8)
                .unwrap()
                .as_deref(),
            Some(b"mail".as_slice())
        );
        assert_eq!(db.account_confirmation_raw_for_receipt(7).unwrap(), None);
    }

    #[test]
    fn feed_state_round_trips_and_match_lists_split_rows() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut state = AccountConfirmationFeedState::new("server", "account");
        state.newest_stored_at = Some(100);
        state.walk_in_progress = true;
        state.walk_cursor = Some("opaque".into());
        state.walk_floor_stored_at = Some(90);
        state.walk_max_stored_at = Some(110);
        state.retry_after_unix = Some(120);
        db.save_account_confirmation_feed_state(&state).unwrap();
        assert_eq!(
            db.account_confirmation_feed_state("server", "account")
                .unwrap(),
            Some(state)
        );

        db.insert_account_confirmation("server", "account", &item("ticketed", 100, Some("jti")))
            .unwrap();
        db.insert_account_confirmation("server", "account", &item("plain", 99, None))
            .unwrap();
        let mut shared = item("shared", 98, None);
        shared.sent_through_share = true;
        db.insert_account_confirmation("server", "account", &shared)
            .unwrap();
        // Another person's letter is no letter of this account's returns,
        // except when this account sent the return.
        let mut lent = item("lent", 97, None);
        lent.access = MailAccess::Lent;
        db.insert_account_confirmation("server", "account", &lent)
            .unwrap();
        let mut sent_here = item("lent, sent here", 96, Some("jti"));
        sent_here.access = MailAccess::Lent;
        sent_here.sent_through_share = true;
        db.insert_account_confirmation("server", "account", &sent_here)
            .unwrap();
        let mut test = item("test", 95, None);
        test.test = true;
        db.insert_account_confirmation("server", "account", &test)
            .unwrap();
        let to_match: Vec<String> = db
            .account_confirmations_for_match("server", "account")
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(to_match, ["ticketed", "lent, sent here"]);
        assert_eq!(
            db.list_unmatched_account_confirmations("server", "account")
                .unwrap()
                .len(),
            2
        );
    }
}
