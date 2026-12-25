//! Receipt repository — save and query submission receipts.

use rusqlite::{OptionalExtension, params};

use super::{Database, DbError, SubmissionReceipt, parse_2551q_period};
use crate::filing_queue::{
    is_audited_1601c_receipt_form_type, parse_1601c_period, receipt_belongs_to_this_generation,
};
use crate::forms::FilingStatus;
use crate::receipt::{BirReceiptConfirmation, split_bir_filename};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptConfirmationOutcome {
    Confirmed,
    Ignored,
}

/// Ordinary re-read state for one stored receipt mail. The first body read is stamped
/// but is not a recheck; `recheck_count` counts only later unverified-evidence re-reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptMailBodyReadState {
    pub recheck_count: i64,
    pub last_body_read_at: Option<String>,
    pub auth_rule_version: i64,
}

/// #860: the receipt row's own identity — the confirmation a mail carries, nothing else.
/// Two mails carrying the same confirmation are the same receipt (one row); two different
/// confirmations are two rows even when they share a filename, which an original and its
/// amendment always do. The separator is not printable, so field content cannot cross fields.
pub(crate) fn receipt_content_key(
    filename: &str,
    received_date: &str,
    received_time: &str,
    raw_text: &str,
    raw_html: Option<&str>,
) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in [
        filename,
        received_date,
        received_time,
        raw_text,
        raw_html.unwrap_or(""),
    ] {
        hasher.update(part.len().to_be_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(hasher.finalize())
}

/// The name BIR knows a file by: no folder, `#email#` part, extension or
/// letter case.
pub(crate) fn receipt_file_base(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let name = name.split('#').next().unwrap_or(name);
    name.to_ascii_lowercase()
        .trim_end_matches(".xml")
        .to_string()
}

/// Whether a return confirmed at `confirmed_at` names this receipt: the same
/// file, received at that time. An imported return keeps the receipt number of
/// the computer it came from, which is another mail's here, so the number
/// alone says nothing.
fn is_receipt_of(receipt: &SubmissionReceipt, filename: &str, confirmed_at: &str) -> bool {
    receipt_file_base(&receipt.filename) == receipt_file_base(filename)
        && confirmed_at.starts_with(&format!(
            "{}T{}",
            receipt.received_date, receipt.received_time
        ))
}

pub(super) fn is_audited_2551q_receipt_form_type(form_type: &str) -> bool {
    matches!(form_type, "2551Qv2018" | "2551Q")
}

/// Where a receipt came from: a BIR email (the matcher), the account server's
/// confirmation feed, or Dev Mode's simulated confirmation of a send it knows
/// only simulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiptSource {
    BirEmail,
    AccountServer,
    DevSimulation,
}

impl ReceiptSource {
    /// Neither the BIR's mail nor the account server's confirmation proves a
    /// dry run (it reached nobody); Dev Mode's simulation confirms one on purpose.
    pub(crate) fn may_confirm(self, dry_run: bool) -> bool {
        !dry_run || self == Self::DevSimulation
    }
}

impl Database {
    fn receipt_authentication_from_row(
        row: &rusqlite::Row<'_>,
        start: usize,
    ) -> Result<Option<crate::receipt_auth::ReceiptAuthenticationVerdict>, rusqlite::Error> {
        let trusted_header: Option<bool> = row.get(start)?;
        let Some(trusted_header) = trusted_header else {
            return Ok(None);
        };
        Ok(Some(crate::receipt_auth::ReceiptAuthenticationVerdict {
            trusted_header,
            dkim_result: row.get(start + 1)?,
            dkim_domain: row.get(start + 2)?,
            dkim_aligned: row.get::<_, Option<bool>>(start + 3)?.unwrap_or(false),
            spf_result: row.get(start + 4)?,
            spf_domain: row.get(start + 5)?,
            spf_aligned: row.get::<_, Option<bool>>(start + 6)?.unwrap_or(false),
            dmarc_result: row.get(start + 7)?,
            dmarc_domain: row.get(start + 8)?,
            dmarc_aligned: row.get::<_, Option<bool>>(start + 9)?.unwrap_or(false),
        }))
    }

    pub fn save_submission_receipt(
        &self,
        receipt: &BirReceiptConfirmation,
    ) -> Result<(SubmissionReceipt, bool), DbError> {
        self.save_submission_receipt_with_email_date(receipt, None)
    }

    /// `email_received_at` is the message's `Date` header as RFC 3339. #860: every receipt
    /// mail is its own row and no write ever overwrites another row. The exact same
    /// confirmation arriving again (a redelivery, a Check-now searching further back) is a
    /// no-op apart from healing a missing mail Date — the content key decides, and the
    /// table's unique index backs it.
    pub fn save_submission_receipt_with_email_date(
        &self,
        receipt: &BirReceiptConfirmation,
        email_received_at: Option<&str>,
    ) -> Result<(SubmissionReceipt, bool), DbError> {
        self.save_submission_receipt_with_email_date_and_authentication(
            receipt,
            email_received_at,
            None,
        )
    }

    /// The same save with the receiving provider's normalized sender-authentication
    /// evidence. The evidence belongs to the stored mail. A later read may only
    /// upgrade unchecked or unverified evidence to Verified; Verified evidence is
    /// never replaced when an exact duplicate mail is read again.
    pub fn save_submission_receipt_with_email_date_and_authentication(
        &self,
        receipt: &BirReceiptConfirmation,
        email_received_at: Option<&str>,
        authentication: Option<&crate::receipt_auth::ReceiptAuthenticationVerdict>,
    ) -> Result<(SubmissionReceipt, bool), DbError> {
        let (tin, form_type, period) = split_bir_filename(&receipt.filename)
            .unwrap_or_else(|| ("".to_string(), "".to_string(), "".to_string()));

        let received_date_str = receipt.date_received.to_string();
        let received_time_str = receipt.time_received.format("%H:%M:%S").to_string();
        let content_key = receipt_content_key(
            &receipt.filename,
            &received_date_str,
            &received_time_str,
            &receipt.raw_text,
            receipt.raw_html.as_deref(),
        );

        if let Some(existing) = self.get_submission_receipt_by_content_key(&content_key)? {
            // The exact receipt we already processed. Rows from before the
            // email date or authentication evidence was kept still learn them here,
            // since every poll re-reads the last 30 days of BIR mail.
            let mut healed = false;
            if existing.email_received_at.is_none()
                && let Some(email_received_at) = email_received_at
            {
                self.conn.execute(
                    "UPDATE submission_receipts SET email_received_at = ?2 WHERE id = ?1",
                    params![existing.id, email_received_at],
                )?;
                healed = true;
            }
            let upgrades_to_verified = authentication.is_some_and(|candidate| {
                crate::receipt_auth::receipt_is_authenticated(candidate)
                    == crate::receipt_auth::Authenticity::Verified
                    && existing.authentication.as_ref().is_none_or(|stored| {
                        crate::receipt_auth::receipt_is_authenticated(stored)
                            != crate::receipt_auth::Authenticity::Verified
                    })
            });
            if upgrades_to_verified && let Some(authentication) = authentication {
                self.conn.execute(
                    "UPDATE submission_receipts SET
                        auth_trusted_header = ?2,
                        auth_dkim_result = ?3,
                        auth_dkim_domain = ?4,
                        auth_dkim_aligned = ?5,
                        auth_spf_result = ?6,
                        auth_spf_domain = ?7,
                        auth_spf_aligned = ?8,
                        auth_dmarc_result = ?9,
                        auth_dmarc_domain = ?10,
                        auth_dmarc_aligned = ?11
                     WHERE id = ?1",
                    params![
                        existing.id,
                        authentication.trusted_header,
                        authentication.dkim_result,
                        authentication.dkim_domain,
                        authentication.dkim_aligned,
                        authentication.spf_result,
                        authentication.spf_domain,
                        authentication.spf_aligned,
                        authentication.dmarc_result,
                        authentication.dmarc_domain,
                        authentication.dmarc_aligned,
                    ],
                )?;
                healed = true;
            }
            if healed {
                let healed = self
                    .get_submission_receipt_by_id(existing.id.expect("stored receipt has an id"))?
                    .unwrap_or(existing);
                return Ok((healed, false));
            }
            return Ok((existing, false));
        }

        // A mail never seen before is a new row, always: nothing is updated in place, so a
        // later mail can never overwrite an earlier receipt's raw text or HTML. The unique
        // index on content_key is the backstop should two saves race.
        let auth_trusted_header = authentication.map(|auth| auth.trusted_header);
        let auth_dkim_result = authentication.and_then(|auth| auth.dkim_result.clone());
        let auth_dkim_domain = authentication.and_then(|auth| auth.dkim_domain.clone());
        let auth_dkim_aligned = authentication.map(|auth| auth.dkim_aligned);
        let auth_spf_result = authentication.and_then(|auth| auth.spf_result.clone());
        let auth_spf_domain = authentication.and_then(|auth| auth.spf_domain.clone());
        let auth_spf_aligned = authentication.map(|auth| auth.spf_aligned);
        let auth_dmarc_result = authentication.and_then(|auth| auth.dmarc_result.clone());
        let auth_dmarc_domain = authentication.and_then(|auth| auth.dmarc_domain.clone());
        let auth_dmarc_aligned = authentication.map(|auth| auth.dmarc_aligned);
        self.conn.execute(
            "INSERT INTO submission_receipts
                (filename, tin, form_type, period, received_date, received_time, source_from, raw_text, raw_html, email_received_at, content_key,
                 auth_trusted_header, auth_dkim_result, auth_dkim_domain, auth_dkim_aligned,
                 auth_spf_result, auth_spf_domain, auth_spf_aligned,
                 auth_dmarc_result, auth_dmarc_domain, auth_dmarc_aligned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
             ON CONFLICT(content_key) DO NOTHING",
            params![
                receipt.filename,
                tin,
                form_type,
                period,
                received_date_str,
                received_time_str,
                receipt.source_from,
                receipt.raw_text,
                receipt.raw_html,
                email_received_at,
                content_key,
                auth_trusted_header,
                auth_dkim_result,
                auth_dkim_domain,
                auth_dkim_aligned,
                auth_spf_result,
                auth_spf_domain,
                auth_spf_aligned,
                auth_dmarc_result,
                auth_dmarc_domain,
                auth_dmarc_aligned,
            ],
        )?;

        let saved = self
            .get_submission_receipt_by_content_key(&content_key)?
            .expect("receipt should exist after save");
        Ok((saved, self.conn.changes() > 0))
    }

    /// The receipt row carrying exactly this confirmation, if one is stored.
    pub fn get_submission_receipt_by_content_key(
        &self,
        content_key: &str,
    ) -> Result<Option<SubmissionReceipt>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, filename, tin, form_type, period, received_date, received_time,
                    source_from, raw_text, raw_html, created_at, email_received_at,
                    auth_trusted_header, auth_dkim_result, auth_dkim_domain, auth_dkim_aligned,
                    auth_spf_result, auth_spf_domain, auth_spf_aligned,
                    auth_dmarc_result, auth_dmarc_domain, auth_dmarc_aligned
             FROM submission_receipts WHERE content_key = ?1 ORDER BY id DESC",
        )?;
        let mut rows = stmt.query(params![content_key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(SubmissionReceipt {
                id: row.get(0)?,
                filename: row.get(1)?,
                tin: row.get(2)?,
                form_type: row.get(3)?,
                period: row.get(4)?,
                received_date: row.get(5)?,
                received_time: row.get(6)?,
                source_from: row.get(7)?,
                raw_text: row.get(8)?,
                raw_html: row.get(9)?,
                email_received_at: row.get(11)?,
                authentication: Self::receipt_authentication_from_row(row, 12)?,
                created_at: row.get(10)?,
            }))
        } else {
            Ok(None)
        }
    }

    /// Every stored receipt row for this filing filename, newest mail first. An original
    /// and its amendment share the filename; each keeps its own row and its own date.
    pub fn get_submission_receipts_by_filename(
        &self,
        filename: &str,
    ) -> Result<Vec<SubmissionReceipt>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, filename, tin, form_type, period, received_date, received_time,
                    source_from, raw_text, raw_html, created_at, email_received_at,
                    auth_trusted_header, auth_dkim_result, auth_dkim_domain, auth_dkim_aligned,
                    auth_spf_result, auth_spf_domain, auth_spf_aligned,
                    auth_dmarc_result, auth_dmarc_domain, auth_dmarc_aligned
             FROM submission_receipts WHERE filename = ?1 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![filename], |row| {
            Ok(SubmissionReceipt {
                id: row.get(0)?,
                filename: row.get(1)?,
                tin: row.get(2)?,
                form_type: row.get(3)?,
                period: row.get(4)?,
                received_date: row.get(5)?,
                received_time: row.get(6)?,
                source_from: row.get(7)?,
                raw_text: row.get(8)?,
                raw_html: row.get(9)?,
                email_received_at: row.get(11)?,
                authentication: Self::receipt_authentication_from_row(row, 12)?,
                created_at: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DbError::Sqlite)
    }

    fn receipt_mail_body_read_state_from_row(
        row: &rusqlite::Row<'_>,
    ) -> Result<ReceiptMailBodyReadState, rusqlite::Error> {
        Ok(ReceiptMailBodyReadState {
            recheck_count: row.get(0)?,
            last_body_read_at: row.get(1)?,
            auth_rule_version: row.get(2)?,
        })
    }

    /// The RFC Message-ID stored for this IMAP key, when one was captured.
    pub fn receipt_mail_rfc_message_id(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<Option<String>, DbError> {
        self.conn
            .query_row(
                "SELECT message_id FROM receipt_mail_messages
                 WHERE uidvalidity = ?1 AND uid = ?2 AND mailbox = ?3",
                params![
                    uidvalidity,
                    uid,
                    crate::profile::normalize_inbox_email(mailbox)
                ],
                |row| row.get(0),
            )
            .optional()
            .map(|value: Option<Option<String>>| value.flatten())
            .map_err(DbError::from)
    }

    /// Ordinary body re-read state for this IMAP key.
    pub fn receipt_mail_body_read_state(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<Option<ReceiptMailBodyReadState>, DbError> {
        self.conn
            .query_row(
                "SELECT recheck_count, last_body_read_at, auth_rule_version
                 FROM receipt_mail_messages
                 WHERE uidvalidity = ?1 AND uid = ?2 AND mailbox = ?3",
                params![
                    uidvalidity,
                    uid,
                    crate::profile::normalize_inbox_email(mailbox)
                ],
                Self::receipt_mail_body_read_state_from_row,
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Ordinary body re-read state across every IMAP key seen for this RFC Message-ID.
    /// The highest count is the message's count; duplicate keys do not multiply one read.
    pub fn receipt_mail_body_read_state_for_message_id(
        &self,
        message_id: &str,
        mailbox: &str,
    ) -> Result<Option<ReceiptMailBodyReadState>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT recheck_count, last_body_read_at, auth_rule_version
             FROM receipt_mail_messages
             WHERE message_id = ?1 AND mailbox = ?2",
        )?;
        let rows = stmt
            .query_map(
                params![message_id, crate::profile::normalize_inbox_email(mailbox)],
                Self::receipt_mail_body_read_state_from_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        if rows.is_empty() {
            return Ok(None);
        }
        let mut state = ReceiptMailBodyReadState {
            recheck_count: 0,
            last_body_read_at: None,
            auth_rule_version: i64::MAX,
        };
        for row in rows {
            state.recheck_count = state.recheck_count.max(row.recheck_count);
            if state.last_body_read_at.as_deref().is_none_or(|current| {
                row.last_body_read_at
                    .as_deref()
                    .is_some_and(|candidate| candidate > current)
            }) {
                state.last_body_read_at = row.last_body_read_at;
            }
            state.auth_rule_version = state.auth_rule_version.min(row.auth_rule_version);
        }
        Ok(Some(state))
    }

    /// Count one later body re-read of an unverified stored mail.
    pub fn record_receipt_mail_recheck(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
        message_id: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "UPDATE receipt_mail_messages
             SET recheck_count = recheck_count + 1,
                 last_body_read_at = :now,
                 auth_rule_version = :rule_version
             WHERE mailbox = :mailbox
               AND ((uidvalidity = :uidvalidity AND uid = :uid)
                    OR (:message_id IS NOT NULL AND message_id = :message_id))",
            rusqlite::named_params! {
                ":now": chrono::Utc::now().to_rfc3339(),
                ":rule_version": crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION,
                ":mailbox": crate::profile::normalize_inbox_email(mailbox),
                ":uidvalidity": uidvalidity,
                ":uid": uid,
                ":message_id": message_id,
            },
        )?;
        Ok(())
    }

    /// Whether a receipt already stored came from this IMAP UIDVALIDITY/UID pair.
    pub fn has_receipt_mail_message(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<bool, DbError> {
        self.conn
            .query_row(
                "SELECT 1 FROM receipt_mail_messages WHERE uidvalidity = ?1 AND uid = ?2 AND mailbox = ?3",
                params![uidvalidity, uid, crate::profile::normalize_inbox_email(mailbox)],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(DbError::from)
    }

    /// The receipt stored for this IMAP key, when one exists.
    pub fn receipt_mail_message_receipt_id(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<Option<i64>, DbError> {
        self.conn
            .query_row(
                "SELECT receipt_id FROM receipt_mail_messages WHERE uidvalidity = ?1 AND uid = ?2 AND mailbox = ?3",
                params![uidvalidity, uid, crate::profile::normalize_inbox_email(mailbox)],
                |row| row.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Remember which mailbox and IMAP key produced a stored receipt. The mailbox is never logged.
    pub fn save_receipt_mail_message(
        &self,
        receipt_id: i64,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<(), DbError> {
        self.save_receipt_mail_message_with_id(receipt_id, uidvalidity, uid, mailbox, None)
    }

    /// Whether this mailbox already stored a message with this RFC Message-ID.
    pub fn has_receipt_mail_message_id(
        &self,
        message_id: &str,
        mailbox: &str,
    ) -> Result<bool, DbError> {
        self.conn
            .query_row(
                "SELECT 1 FROM receipt_mail_messages WHERE message_id = ?1 AND mailbox = ?2",
                params![message_id, crate::profile::normalize_inbox_email(mailbox)],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(DbError::from)
    }

    /// The receipt stored for this RFC Message-ID, when one exists.
    pub fn receipt_mail_message_id_receipt_id(
        &self,
        message_id: &str,
        mailbox: &str,
    ) -> Result<Option<i64>, DbError> {
        self.conn
            .query_row(
                "SELECT receipt_id FROM receipt_mail_messages WHERE message_id = ?1 AND mailbox = ?2",
                params![message_id, crate::profile::normalize_inbox_email(mailbox)],
                |row| row.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Forget one IMAP key whose receipt row is gone.
    pub fn delete_receipt_mail_message(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM receipt_mail_messages WHERE uidvalidity = ?1 AND uid = ?2 AND mailbox = ?3",
            params![uidvalidity, uid, crate::profile::normalize_inbox_email(mailbox)],
        )?;
        Ok(())
    }

    /// Forget one Message-ID whose receipt row is gone.
    pub fn delete_receipt_mail_message_id(
        &self,
        message_id: &str,
        mailbox: &str,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM receipt_mail_messages WHERE message_id = ?1 AND mailbox = ?2",
            params![message_id, crate::profile::normalize_inbox_email(mailbox)],
        )?;
        Ok(())
    }

    /// Remember which mailbox, IMAP key and Message-ID produced a stored receipt.
    pub fn save_receipt_mail_message_with_id(
        &self,
        receipt_id: i64,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
        message_id: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO receipt_mail_messages
                (receipt_id, uidvalidity, uid, mailbox, message_id, last_body_read_at, auth_rule_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(uidvalidity, uid, mailbox) DO NOTHING",
            params![
                receipt_id,
                uidvalidity,
                uid,
                crate::profile::normalize_inbox_email(mailbox),
                message_id,
                chrono::Utc::now().to_rfc3339(),
                crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION,
            ],
        )?;
        Ok(())
    }

    /// Count a skipped receipt mail by reason, with no addresses, subjects, TINs or body text.
    pub fn record_receipt_mail_skip(
        &self,
        uidvalidity: u32,
        uid: u32,
        mailbox: &str,
        reason: &str,
        size: Option<u32>,
    ) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO receipt_mail_skips (uidvalidity, uid, mailbox, reason, size)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(uidvalidity, uid, mailbox, reason) DO NOTHING",
            params![
                uidvalidity,
                uid,
                crate::profile::normalize_inbox_email(mailbox),
                reason,
                size
            ],
        )?;
        Ok(())
    }

    /// `(too large, size unknown)` skipped receipt mail counts for a mailbox.
    pub fn receipt_mail_skip_counts(&self, mailbox: &str) -> Result<(i64, i64), DbError> {
        let count = |reason: &str| {
            self.conn.query_row(
                "SELECT COUNT(*) FROM receipt_mail_skips WHERE mailbox = ?1 AND reason = ?2",
                params![crate::profile::normalize_inbox_email(mailbox), reason],
                |row| row.get::<_, i64>(0),
            )
        };
        Ok((count("too_large")?, count("size_unknown")?))
    }

    fn receipt_mailbox(&self, receipt_id: i64) -> Result<Option<String>, DbError> {
        self.conn
            .query_row(
                "SELECT mailbox FROM receipt_mail_messages WHERE receipt_id = ?1",
                params![receipt_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    fn mailbox_has_verified_access(&self, mailbox: &str) -> Result<bool, DbError> {
        if self
            .inbox_oauth_tokens(mailbox)?
            .is_some_and(|tokens| tokens.has_usable_refresh())
        {
            return Ok(true);
        }
        Ok(self.list_profiles()?.into_iter().any(|profile| {
            crate::profile::inbox_emails_match(profile.inbox_email(), mailbox)
                && profile.has_verified_imap_app_password()
        }))
    }

    /// A mailed receipt confirms only for a profile that uses the mailbox which received it,
    /// and only while that mailbox has a verified app-password credential or usable Google grant.
    pub(crate) fn receipt_mailbox_may_confirm(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
    ) -> Result<bool, DbError> {
        if matches!(
            source,
            ReceiptSource::DevSimulation | ReceiptSource::AccountServer
        ) {
            return Ok(true);
        }
        let Some(receipt_id) = receipt.id else {
            return Ok(false);
        };
        let Some(mailbox) = self.receipt_mailbox(receipt_id)? else {
            return Ok(false);
        };
        let Some(profile) = self.get_profile(&receipt.tin)? else {
            return Ok(false);
        };
        Ok(
            crate::profile::inbox_emails_match(profile.inbox_email(), &mailbox)
                && self.mailbox_has_verified_access(&mailbox)?,
        )
    }

    /// Whether this BIR mail has confirmed a return already: one mail answers
    /// one file. The stored returns say so, and the history of the amended
    /// ones, so it holds for every form and after a restart.
    ///
    /// A return is asked only about mails that name its file. The mail is the
    /// one that confirmed it when it is the same stored receipt with the same
    /// received time, or has the same message id. A copy that reached the app
    /// another way is known by BIR's received time, unless the message ids
    /// tell the two apart. The account server ties its receipt to one send by
    /// ticket, so only the receipt itself counts there.
    ///
    /// An imported return keeps the receipt number of the computer it came
    /// from, which is another mail's here: a number counts only where the
    /// receipt stored under it has the return's file name and time.
    pub(crate) fn receipt_is_spent(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
    ) -> Result<bool, DbError> {
        let Some(id) = receipt.id else {
            return Ok(false);
        };
        let file = receipt_file_base(&receipt.filename);
        let received = format!("{}T{}", receipt.received_date, receipt.received_time);
        let messages = self.receipt_message_ids(id)?;
        let mut stmt = self.conn.prepare(
            "SELECT json_extract(data_json, '$.receipt_id'),
                    json_extract(data_json, '$.confirmed_at'),
                    json_extract(data_json, '$.submission_filename')
             FROM form_drafts
             WHERE json_valid(data_json)
               AND (json_extract(data_json, '$.receipt_id') IS NOT NULL
                    OR json_extract(data_json, '$.confirmed_at') IS NOT NULL)
             UNION ALL
             SELECT receipt_id, confirmed_at, submission_filename
             FROM amendment_snapshots WHERE confirmed_at IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        for row in rows {
            let (used, confirmed_at, name) = row?;
            if name.is_none_or(|name| receipt_file_base(&name) != file) {
                continue;
            }
            let confirmed_at = confirmed_at.unwrap_or_default();
            let same_time = confirmed_at.starts_with(&received);
            if used == Some(id) && same_time {
                return Ok(true);
            }
            if source == ReceiptSource::AccountServer {
                continue;
            }
            let theirs = match used {
                Some(used) => match self.get_submission_receipt_by_id(used)? {
                    Some(kept) if is_receipt_of(&kept, &receipt.filename, &confirmed_at) => {
                        self.receipt_message_ids(used)?
                    }
                    _ => Vec::new(),
                },
                None => Vec::new(),
            };
            if messages.iter().any(|message| theirs.contains(message))
                || (same_time && (messages.is_empty() || theirs.is_empty()))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn receipt_message_ids(&self, receipt_id: i64) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT message_id FROM receipt_mail_messages
             WHERE receipt_id = ?1 AND message_id IS NOT NULL",
        )?;
        let ids = stmt.query_map(params![receipt_id], |row| row.get(0))?;
        ids.collect::<Result<_, _>>().map_err(DbError::from)
    }

    /// Provenance recorded for one stored receipt: `bir_email` for every row
    /// written before the account feed existed, `account_server` for a feed row.
    pub fn submission_receipt_source(&self, id: i64) -> Result<Option<String>, DbError> {
        self.conn
            .query_row(
                "SELECT receipt_source FROM submission_receipts WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    /// Store the receipt evidenced by one account-feed item. Its identity is
    /// the feed item, never the mail body: the raw mail is fetched later and
    /// can never change this row.
    pub fn save_account_server_receipt(
        &self,
        server_url: &str,
        account_key: &str,
        confirmation_id: &str,
        receipt: &BirReceiptConfirmation,
        email_received_at: Option<&str>,
    ) -> Result<(SubmissionReceipt, bool), DbError> {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        for part in [server_url, account_key, confirmation_id] {
            hasher.update(part.len().to_be_bytes());
            hasher.update(part.as_bytes());
        }
        let content_key = format!("account-server:{}", hex::encode(hasher.finalize()));
        if let Some(existing) = self.get_submission_receipt_by_content_key(&content_key)? {
            return Ok((existing, false));
        }
        let (tin, form_type, period) = split_bir_filename(&receipt.filename)
            .unwrap_or_else(|| ("".to_string(), "".to_string(), "".to_string()));
        let changes = self.conn.execute(
            "INSERT INTO submission_receipts
                (filename, tin, form_type, period, received_date, received_time, source_from,
                 raw_text, raw_html, email_received_at, content_key, receipt_source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'account_server')",
            params![
                receipt.filename,
                tin,
                form_type,
                period,
                receipt.date_received.to_string(),
                receipt.time_received.format("%H:%M:%S").to_string(),
                receipt.source_from,
                receipt.raw_text,
                receipt.raw_html,
                email_received_at,
                content_key,
            ],
        )?;
        let saved = self
            .get_submission_receipt_by_content_key(&content_key)?
            .ok_or_else(|| DbError::Other("account receipt missing after save".into()))?;
        Ok((saved, changes > 0))
    }

    /// The receipt a confirmed return names by its number, or nothing where
    /// the receipt under that number is another return's.
    pub fn receipt_of_confirmed_return(
        &self,
        receipt_id: i64,
        filename: &str,
        confirmed_at: &str,
    ) -> Result<Option<SubmissionReceipt>, DbError> {
        Ok(self
            .get_submission_receipt_by_id(receipt_id)?
            .filter(|receipt| is_receipt_of(receipt, filename, confirmed_at)))
    }

    pub fn get_submission_receipt_by_id(
        &self,
        id: i64,
    ) -> Result<Option<SubmissionReceipt>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, filename, tin, form_type, period, received_date, received_time,
                    source_from, raw_text, raw_html, created_at, email_received_at,
                    auth_trusted_header, auth_dkim_result, auth_dkim_domain, auth_dkim_aligned,
                    auth_spf_result, auth_spf_domain, auth_spf_aligned,
                    auth_dmarc_result, auth_dmarc_domain, auth_dmarc_aligned
             FROM submission_receipts WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(SubmissionReceipt {
                id: row.get(0)?,
                filename: row.get(1)?,
                tin: row.get(2)?,
                form_type: row.get(3)?,
                period: row.get(4)?,
                received_date: row.get(5)?,
                received_time: row.get(6)?,
                source_from: row.get(7)?,
                raw_text: row.get(8)?,
                raw_html: row.get(9)?,
                email_received_at: row.get(11)?,
                authentication: Self::receipt_authentication_from_row(row, 12)?,
                created_at: row.get(10)?,
            }))
        } else {
            Ok(None)
        }
    }

    /// A BIR email's receipt confirms the period's Submitted 2551Q, never a
    /// dry run (it reached nobody; the receipt is then Ignored, as one with
    /// no return is).
    pub fn confirm_2551q_from_receipt(
        &self,
        receipt: &SubmissionReceipt,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_2551q_from_receipt_as(receipt, ReceiptSource::BirEmail, None)
    }

    fn confirm_2551q_from_receipt_as(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
        expected_draft_id: Option<i64>,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        if !is_audited_2551q_receipt_form_type(&receipt.form_type) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        let Some((year, quarter)) = parse_2551q_period(&receipt.period) else {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        };

        let mut draft = match if let Some(expected) = expected_draft_id {
            self.conn
                .query_row(
                    "SELECT data_json FROM form_drafts
                     WHERE id = ?1 AND tin = ?2 AND form_code = '2551Q'
                       AND taxable_year = ?3 AND quarter = ?4",
                    params![expected, &receipt.tin, i64::from(year), i64::from(quarter)],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .map(|raw| {
                    let mut draft: crate::forms::form_2551q::Form2551QDraft =
                        serde_json::from_str(&raw)?;
                    draft.id = Some(expected);
                    Ok::<_, DbError>(draft)
                })
                .transpose()?
        } else {
            self.get_2551q_draft(&receipt.tin, year, quarter)?
        } {
            Some(draft) => draft,
            None => return Ok(ReceiptConfirmationOutcome::Ignored),
        };
        if expected_draft_id.is_some_and(|expected| draft.id != Some(expected)) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let receipt_id = receipt.id.ok_or_else(|| {
            DbError::Other(
                "A receipt must be persisted before it can confirm a submission".to_string(),
            )
        })?;
        if self.receipt_is_spent(receipt, source)?
            || !self.receipt_mailbox_may_confirm(receipt, source)?
        {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        // Only confirm forms that are currently in Submitted status
        if !matches!(draft.status, FilingStatus::Submitted) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        if !source.may_confirm(draft.submitted_dry_run) {
            tracing::info!(
                "Ignoring receipt {}: the 2551Q for its period was a dry run",
                crate::logging::submission_filename_for_log(&receipt.filename)
            );
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let submitted_at = draft.submitted_at.as_deref().ok_or_else(|| {
            DbError::Other("Submitted 2551Q draft has no submission timestamp".to_string())
        })?;
        chrono::DateTime::parse_from_rfc3339(submitted_at).map_err(|error| {
            DbError::Other(format!(
                "Submitted 2551Q draft has an invalid submission timestamp: {error}"
            ))
        })?;
        let date_str = format!("{}T{}", receipt.received_date, receipt.received_time);
        let receipt_naive = chrono::NaiveDateTime::parse_from_str(&date_str, "%Y-%m-%dT%H:%M:%S")
            .map_err(|error| {
            DbError::Other(format!(
                "Receipt has an invalid received timestamp: {error}"
            ))
        })?;
        let offset = chrono::FixedOffset::east_opt(8 * 3600)
            .ok_or_else(|| DbError::Other("UTC+08:00 offset is unavailable".to_string()))?;
        use chrono::TimeZone;
        let receipt_dt = offset
            .from_local_datetime(&receipt_naive)
            .single()
            .ok_or_else(|| DbError::Other("Receipt received timestamp is ambiguous".to_string()))?;
        // BIR stamps the file when the SFTP PUT lands (minute precision);
        // `submitted_at` is written after PUT returns. Floor on the queue
        // time, as 1601C does, or a same-minute receipt is ignored forever.
        let authorized_at = draft
            .queue_authorization
            .as_ref()
            .map(|auth| auth.authorized_at.as_str());
        if !receipt_belongs_to_this_generation(receipt_dt, authorized_at, submitted_at) {
            tracing::info!(
                "Ignoring old receipt {} for 2551Q draft submitted at {}",
                crate::logging::submission_filename_for_log(&receipt.filename),
                submitted_at
            );
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        draft.transition_to_confirmed(date_str, Some(receipt_id), Some(receipt.filename.clone()));
        self.save_confirmed_2551q_draft(&draft)?;
        Ok(ReceiptConfirmationOutcome::Confirmed)
    }

    /// A BIR email's receipt confirms the period's Submitted 1601C, never a
    /// dry run (see [`Self::confirm_2551q_from_receipt`]).
    pub fn confirm_1601c_from_receipt(
        &self,
        receipt: &SubmissionReceipt,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_1601c_from_receipt_as(receipt, ReceiptSource::BirEmail, None)
    }

    fn confirm_1601c_from_receipt_as(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
        expected_draft_id: Option<i64>,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        if !is_audited_1601c_receipt_form_type(&receipt.form_type) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        let Some((year, month)) = parse_1601c_period(&receipt.period) else {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        };

        let mut draft = match if let Some(expected) = expected_draft_id {
            self.conn
                .query_row(
                    "SELECT data_json FROM form_drafts
                     WHERE id = ?1 AND tin = ?2 AND form_code = '1601C'
                       AND taxable_year = ?3 AND quarter = ?4",
                    params![expected, &receipt.tin, i64::from(year), i64::from(month)],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .map(|raw| {
                    let mut draft: crate::forms::form_1601c::Form1601CDraft =
                        serde_json::from_str(&raw)?;
                    draft.id = Some(expected);
                    Ok::<_, DbError>(draft)
                })
                .transpose()?
        } else {
            self.get_1601c_draft(&receipt.tin, year, month)?
        } {
            Some(draft) => draft,
            None => return Ok(ReceiptConfirmationOutcome::Ignored),
        };
        if expected_draft_id.is_some_and(|expected| draft.id != Some(expected)) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let receipt_id = receipt.id.ok_or_else(|| {
            DbError::Other(
                "A receipt must be persisted before it can confirm a submission".to_string(),
            )
        })?;
        if self.receipt_is_spent(receipt, source)?
            || !self.receipt_mailbox_may_confirm(receipt, source)?
        {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        if !matches!(draft.status, FilingStatus::Submitted) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        if !source.may_confirm(draft.submitted_dry_run) {
            tracing::info!(
                "Ignoring receipt {}: the 1601C for its period was a dry run",
                crate::logging::submission_filename_for_log(&receipt.filename)
            );
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let submitted_at = draft.submitted_at.as_deref().ok_or_else(|| {
            DbError::Other("Submitted 1601C draft has no submission timestamp".to_string())
        })?;
        chrono::DateTime::parse_from_rfc3339(submitted_at).map_err(|error| {
            DbError::Other(format!(
                "Submitted 1601C draft has an invalid submission timestamp: {error}"
            ))
        })?;
        let date_str = format!("{}T{}", receipt.received_date, receipt.received_time);
        let receipt_naive = chrono::NaiveDateTime::parse_from_str(&date_str, "%Y-%m-%dT%H:%M:%S")
            .map_err(|error| {
            DbError::Other(format!(
                "Receipt has an invalid received timestamp: {error}"
            ))
        })?;
        let offset = chrono::FixedOffset::east_opt(8 * 3600)
            .ok_or_else(|| DbError::Other("UTC+08:00 offset is unavailable".to_string()))?;
        use chrono::TimeZone;
        let receipt_dt = offset
            .from_local_datetime(&receipt_naive)
            .single()
            .ok_or_else(|| DbError::Other("Receipt received timestamp is ambiguous".to_string()))?;
        let authorized_at = draft
            .queue_authorization
            .as_ref()
            .map(|auth| auth.authorized_at.as_str());
        if !receipt_belongs_to_this_generation(receipt_dt, authorized_at, submitted_at) {
            tracing::info!(
                "Ignoring old receipt {} for 1601C draft submitted at {}",
                crate::logging::submission_filename_for_log(&receipt.filename),
                submitted_at
            );
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }

        draft.transition_to_confirmed(date_str, Some(receipt_id), Some(receipt.filename.clone()));
        self.save_confirmed_1601c_draft(&draft)?;
        Ok(ReceiptConfirmationOutcome::Confirmed)
    }

    /// Confirm whichever queued form the receipt of a BIR email belongs to.
    /// A dry run is never confirmed: the receipt is Ignored, exactly as a
    /// receipt with no matching return is (it stays saved, unmatched; no
    /// alert, no notice).
    pub fn confirm_submission_from_receipt(
        &self,
        receipt: &SubmissionReceipt,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_submission_from_receipt_as(receipt, ReceiptSource::BirEmail, None)
    }

    /// Dev Mode's simulated BIR email ([`crate::dev_mode::simulate_bir_confirmation`],
    /// debug builds only): the same matching, and it may confirm a dry run,
    /// which is what it simulates. A real BIR email never comes this way.
    pub(crate) fn confirm_simulated_submission_from_receipt(
        &self,
        receipt: &SubmissionReceipt,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_submission_from_receipt_as(receipt, ReceiptSource::DevSimulation, None)
    }

    /// Confirm the exact submitted draft the account-feed matcher chose. Any
    /// other draft the receipt-shaped lookup selects is a refusal, never a
    /// confirmation of an original or amendment with the same filename.
    pub fn confirm_account_server_submission_from_receipt(
        &self,
        receipt: &SubmissionReceipt,
        expected_draft_id: i64,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_submission_from_receipt_as(
            receipt,
            ReceiptSource::AccountServer,
            Some(expected_draft_id),
        )
    }

    fn confirm_submission_from_receipt_as(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
        expected_draft_id: Option<i64>,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        if source == ReceiptSource::BirEmail {
            let verdict = receipt.authentication.clone().unwrap_or_default();
            if crate::receipt_auth::receipt_is_authenticated(&verdict)
                != crate::receipt_auth::Authenticity::Verified
            {
                return Ok(ReceiptConfirmationOutcome::Ignored);
            }
        }
        if is_audited_1601c_receipt_form_type(&receipt.form_type) {
            self.confirm_1601c_from_receipt_as(receipt, source, expected_draft_id)
        } else if is_audited_2551q_receipt_form_type(&receipt.form_type) {
            self.confirm_2551q_from_receipt_as(receipt, source, expected_draft_id)
        } else if let Some(kind) =
            crate::forms::queueable::QueueableKind::from_form_type(&receipt.form_type)
        {
            crate::with_queueable_kind!(kind, F => self.confirm_queueable_from_receipt_as::<F>(receipt, source, expected_draft_id))
        } else {
            Ok(ReceiptConfirmationOutcome::Ignored)
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::forms::form_1601c::Form1601CDraft;

    fn receipt(form_type: &str) -> SubmissionReceipt {
        SubmissionReceipt {
            id: None,
            filename: format!("123456789000-{form_type}-122026Q1.xml"),
            tin: "123456789000".to_string(),
            form_type: form_type.to_string(),
            period: "122026Q1".to_string(),
            received_date: "2026-04-25".to_string(),
            received_time: "12:00:00".to_string(),
            source_from: None,
            raw_text: "test receipt".to_string(),
            raw_html: None,
            email_received_at: None,
            authentication: Some(crate::receipt_auth::verified_bir_authentication_for_tests()),
            created_at: None,
        }
    }

    fn receipt_count(db: &Database, filename: &str) -> i64 {
        db.conn
            .query_row(
                "SELECT count(*) FROM submission_receipts WHERE filename = ?1",
                params![filename],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn bir_receipt(day: u32, text: &str) -> BirReceiptConfirmation {
        BirReceiptConfirmation {
            filename: "123456789000-1601Cv2018-092026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 10, day).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: text.to_string(),
            raw_html: None,
        }
    }

    /// #860 box 1: the original's mail and the amendment's mail are two rows, each its own.
    #[test]
    fn two_receipt_mails_for_one_filing_each_keep_their_own_row() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let filename = "123456789000-1601Cv2018-092026.xml";
        let (original, is_new) = db
            .save_submission_receipt(&bir_receipt(10, "original"))
            .unwrap();
        assert!(is_new);
        let (amendment, is_new) = db
            .save_submission_receipt(&bir_receipt(20, "amendment"))
            .unwrap();
        assert!(is_new, "the amendment's mail is its own row");
        assert_ne!(amendment.id, original.id, "one stored row per receipt mail");
        assert_eq!(receipt_count(&db, filename), 2);
        let original_row = db
            .get_submission_receipt_by_id(original.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(original_row.raw_text, "original");
        assert_eq!(original_row.received_date, "2026-10-10");
        let amendment_row = db
            .get_submission_receipt_by_id(amendment.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(amendment_row.raw_text, "amendment");
        assert_eq!(amendment_row.received_date, "2026-10-20");
    }

    /// The number a return names its receipt by counts only where the receipt
    /// under it is the return's own: its file, at the time it was confirmed.
    #[test]
    fn a_receipt_number_counts_only_for_the_returns_own_file_and_time() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let (original, _) = db
            .save_submission_receipt(&bir_receipt(10, "original"))
            .unwrap();
        let id = original.id.unwrap();
        let read = |id: i64, filename: &str, confirmed_at: &str| {
            db.receipt_of_confirmed_return(id, filename, confirmed_at)
                .unwrap()
                .map(|receipt| receipt.raw_text)
        };
        let filed_as = "123456789000-1601Cv2018-092026#filer@example.com#.xml";
        for confirmed_at in ["2026-10-10T09:00:00", "2026-10-10T09:00:00+08:00"] {
            assert_eq!(
                read(id, filed_as, confirmed_at).as_deref(),
                Some("original"),
                "{confirmed_at}"
            );
        }
        for (filename, confirmed_at, case) in [
            (
                "987654321000-1601Cv2018-092026#filer@example.com#.xml",
                "2026-10-10T09:00:00",
                "another taxpayer's return",
            ),
            (
                "123456789000-1601Cv2018-082026#filer@example.com#.xml",
                "2026-10-10T09:00:00",
                "another month",
            ),
            (filed_as, "2026-10-20T09:00:00", "the month's amendment"),
        ] {
            assert_eq!(read(id, filename, confirmed_at), None, "{case}");
        }
        assert_eq!(read(id + 1, filed_as, "2026-10-10T09:00:00"), None);
    }

    /// #860 box 1: an exact redelivery — the same confirmation arriving again — is ignored:
    /// no second row, no change to the first.
    #[test]
    fn an_exact_redelivery_is_ignored_and_never_duplicates() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let filename = "123456789000-1601Cv2018-092026.xml";
        let (first, is_new) = db
            .save_submission_receipt(&bir_receipt(10, "original"))
            .unwrap();
        assert!(is_new);
        let (again, is_new) = db
            .save_submission_receipt(&bir_receipt(10, "original"))
            .unwrap();
        assert!(!is_new, "the exact same receipt is not a new row");
        assert_eq!(again.id, first.id);
        assert_eq!(receipt_count(&db, filename), 1);
    }

    /// #860 box 1: a later mail never overwrites an earlier receipt's raw text or HTML —
    /// not even when it confirms a newer filing of the same form.
    #[test]
    fn a_later_mail_never_overwrites_the_earlier_raw_text_or_html() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let filename = "123456789000-1601Cv2018-092026.xml";
        let mut first_mail = bir_receipt(10, "original text");
        first_mail.raw_html = Some("<b>original html</b>".to_string());
        let (original, _) = db.save_submission_receipt(&first_mail).unwrap();
        let mut later_mail = bir_receipt(20, "amendment text");
        later_mail.raw_html = Some("<b>amendment html</b>".to_string());
        db.save_submission_receipt(&later_mail).unwrap();
        let original_row = db
            .get_submission_receipt_by_id(original.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(original_row.raw_text, "original text");
        assert_eq!(
            original_row.raw_html.as_deref(),
            Some("<b>original html</b>")
        );
        assert_eq!(receipt_count(&db, filename), 2);
    }

    /// #508's ordering rule, restated for #860's one-row-per-mail: nothing ever replaces
    /// anything. The original and the amendment are two rows; an older receipt read again
    /// leaves both exactly as they were.
    #[test]
    fn an_older_receipt_read_again_never_disturbs_either_row() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let at = |day: u32, text: &str| BirReceiptConfirmation {
            filename: "123456789000-1601Cv2018-092026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 10, day).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: text.to_string(),
            raw_html: None,
        };
        let (original, _) = db.save_submission_receipt(&at(10, "original")).unwrap();
        let (amendment, is_new) = db.save_submission_receipt(&at(20, "amendment")).unwrap();
        assert!(is_new, "the amendment's mail is its own row");
        assert_ne!(
            amendment.id, original.id,
            "#860: one stored row per receipt mail, nothing replaces anything"
        );

        // An older receipt read again (Check now can search further back) disturbs neither row.
        let (kept, is_new) = db.save_submission_receipt(&at(10, "original")).unwrap();
        assert!(!is_new);
        assert_eq!(kept.id, original.id);
        assert_eq!(kept.raw_text, "original");
        let stored_amendment = db
            .get_submission_receipt_by_id(amendment.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(stored_amendment.raw_text, "amendment");
        assert_eq!(stored_amendment.received_date, "2026-10-20");
        let stored_original = db
            .get_submission_receipt_by_id(original.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(stored_original.raw_text, "original");
        assert_eq!(stored_original.received_date, "2026-10-10");
    }

    #[test]
    fn two_mail_identities_can_point_to_one_receipt_row() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let confirmation = BirReceiptConfirmation {
            filename: "123456789000-1601Cv2018-092026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 10).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            source_from: None,
            raw_text: "receipt".to_string(),
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        let receipt_id = saved.id.unwrap();
        db.save_receipt_mail_message(receipt_id, 123, 1, "inbox@example.test")
            .unwrap();
        db.save_receipt_mail_message(receipt_id, 123, 2, "inbox@example.test")
            .unwrap();
        assert_eq!(
            db.receipt_mail_message_receipt_id(123, 1, "inbox@example.test")
                .unwrap(),
            Some(receipt_id)
        );
        assert_eq!(
            db.receipt_mail_message_receipt_id(123, 2, "inbox@example.test")
                .unwrap(),
            Some(receipt_id)
        );
    }

    #[test]
    fn email_date_is_stored_and_kept_across_a_re_save_without_it() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let confirmation = BirReceiptConfirmation {
            filename: "123456789000-1601Cv2018-092026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 12).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(14, 52, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let (saved, is_new) = db
            .save_submission_receipt_with_email_date(
                &confirmation,
                Some("2026-09-12T14:59:00+08:00"),
            )
            .unwrap();
        assert!(is_new);
        assert_eq!(
            saved.email_received_at.as_deref(),
            Some("2026-09-12T14:59:00+08:00")
        );

        let again = db
            .get_submission_receipt_by_id(saved.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            again.email_received_at.as_deref(),
            Some("2026-09-12T14:59:00+08:00")
        );
    }

    #[test]
    fn a_receipt_stored_before_the_email_date_learns_it_on_the_next_poll() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let confirmation = BirReceiptConfirmation {
            filename: "123456789000-1601Cv2018-112026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 12).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(14, 52, 0).unwrap(),
            source_from: None,
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let (first, _) = db.save_submission_receipt(&confirmation).unwrap();
        assert!(first.email_received_at.is_none());

        let (healed, is_new) = db
            .save_submission_receipt_with_email_date(
                &confirmation,
                Some("2026-09-12T14:59:00+08:00"),
            )
            .unwrap();
        assert!(!is_new, "same receipt, not a new one");
        assert_eq!(healed.id, first.id);
        assert_eq!(
            healed.email_received_at.as_deref(),
            Some("2026-09-12T14:59:00+08:00")
        );
    }

    #[test]
    fn receipt_form_aliases_are_closed_and_explicit() {
        assert!(is_audited_2551q_receipt_form_type("2551Qv2018"));
        assert!(is_audited_2551q_receipt_form_type("2551Q"));
        assert!(!is_audited_2551q_receipt_form_type("2551Qv2024"));
        assert!(!is_audited_2551q_receipt_form_type("1601C"));
    }

    #[test]
    fn unrelated_or_unmatched_receipts_report_ignored() {
        let database = Database::open_in_memory_for_tests().unwrap();
        assert_eq!(
            database
                .confirm_2551q_from_receipt(&receipt("1601C"))
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
        assert_eq!(
            database
                .confirm_2551q_from_receipt(&receipt("2551Q"))
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
    }

    #[test]
    fn save_submission_receipt_strips_iaf_email_from_period() {
        let database = Database::open_in_memory_for_tests().unwrap();
        let confirmation = BirReceiptConfirmation {
            filename: "00000000000000-1601Cv2018-092026#filer@example.com#.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 10).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(14, 30, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "test".to_string(),
            raw_html: None,
        };
        let (saved, is_new) = database.save_submission_receipt(&confirmation).unwrap();
        assert!(is_new);
        assert_eq!(saved.tin, "00000000000000");
        assert_eq!(saved.form_type, "1601Cv2018");
        assert_eq!(saved.period, "092026");
        assert_eq!(
            saved.filename,
            "00000000000000-1601Cv2018-092026#filer@example.com#.xml"
        );
    }

    #[test]
    fn confirm_1601c_from_receipt_advances_submitted_fixture() {
        use crate::db::Claim1601CSubmissionResult;
        use crate::filing_queue::mandatory_lab_1601c_draft;
        use crate::forms::FilingStatus;

        let db = Database::open_in_memory_for_tests().unwrap();
        let mut queued = mandatory_lab_1601c_draft();
        queued.transition_to_queued().unwrap();
        db.save_queued_1601c_draft(&queued).unwrap();
        let fingerprint = queued.queued_submission_fingerprint.clone();
        let retry = queued.next_retry_at.clone();
        let claim = db
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &fingerprint,
                &retry,
                0,
            )
            .unwrap();
        let Claim1601CSubmissionResult::Claimed { mut draft, token } = claim else {
            panic!("expected claim");
        };
        let filename = queued.default_submission_filename();
        draft.transition_to_submitted(filename.clone(), false);
        db.finish_claimed_1601c_submission(&draft, &token).unwrap();

        let confirmation = BirReceiptConfirmation {
            filename: filename.clone(),
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "test".to_string(),
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&saved)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let confirmed = db
            .get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
        assert_eq!(confirmed.tax_36_total_amount_payable, 0.0);
        assert_eq!(
            confirmed.submission_filename.as_deref(),
            Some(filename.as_str())
        );
    }

    #[test]
    fn a_receipt_from_another_mailbox_does_not_confirm_the_return() {
        use crate::forms::FilingStatus;
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.imap_email = Some("right@example.test".to_string());
        db.save_profile(profile).unwrap();
        let queued = crate::filing_queue::mandatory_lab_1601c_draft();
        let submitted = submit_lab_1601c(&db, queued.clone());
        assert_eq!(submitted.status, FilingStatus::Submitted);
        let confirmation = BirReceiptConfirmation {
            filename: queued.default_submission_filename(),
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "test".to_string(),
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        db.save_receipt_mail_message(saved.id.unwrap(), 123, 9, "other@example.test")
            .unwrap();
        assert_eq!(
            db.confirm_submission_from_receipt(&saved).unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
    }

    fn submit_lab_1601c(db: &Database, mut queued: Form1601CDraft) -> Form1601CDraft {
        use crate::db::Claim1601CSubmissionResult;

        queued.transition_to_queued().unwrap();
        db.save_queued_1601c_draft(&queued).unwrap();
        let fingerprint = queued.queued_submission_fingerprint.clone();
        let retry = queued.next_retry_at.clone();
        let claim = db
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &fingerprint,
                &retry,
                0,
            )
            .unwrap();
        let Claim1601CSubmissionResult::Claimed { mut draft, token } = claim else {
            panic!("expected claim");
        };
        let filename = queued.default_submission_filename();
        draft.transition_to_submitted(filename, false);
        db.finish_claimed_1601c_submission(&draft, &token).unwrap();
        db.get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap()
    }

    fn overwrite_1601c_generation_timestamps(
        db: &Database,
        draft: &Form1601CDraft,
        authorized_at: &str,
        submitted_at: &str,
    ) {
        let mut stored = db
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        stored
            .queue_authorization
            .as_mut()
            .expect("queued fixture records authorization")
            .authorized_at = authorized_at.to_string();
        stored.submitted_at = Some(submitted_at.to_string());
        let json = serde_json::to_string(&stored).unwrap();
        db.conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1
                 WHERE tin = ?2 AND form_code = '1601C'
                   AND taxable_year = ?3 AND quarter = ?4",
                rusqlite::params![
                    json,
                    stored.tin,
                    i64::from(stored.taxable_year),
                    i64::from(stored.month)
                ],
            )
            .unwrap();
    }

    #[test]
    fn confirm_1601c_matches_stripped_october_receipt_filename() {
        use crate::filing_queue::mandatory_lab_1601c_october_2026_draft;
        use crate::forms::FilingStatus;
        use crate::receipt::parse_bir_receipt_email;

        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_lab_1601c(&db, mandatory_lab_1601c_october_2026_draft());
        let iaf = submitted
            .submission_filename
            .clone()
            .expect("submitted IAF");
        assert_eq!(
            iaf,
            "00000000000000-1601Cv2018-102026#filer@example.com#.xml"
        );

        // Live email used 11 September 2026 3:13 PM. Tests must not use that
        // date against Utc::now() or the receipt can predate queue time.
        let parsed = parse_bir_receipt_email(
            r#"ebirforms-noreply@bir.gov.ph

This confirms receipt of your submission with the following details subject to validation by BIR:

File name: 00000000000000-1601Cv2018-102026.xml
Date received by BIR: 11 September 2026
Time received by BIR: 3:13 PM
"#,
            None,
        )
        .unwrap();
        assert_eq!(parsed.filename, "00000000000000-1601Cv2018-102026.xml");

        let confirmation = BirReceiptConfirmation {
            filename: parsed.filename,
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: parsed.time_received,
            source_from: parsed.source_from,
            raw_text: parsed.raw_text,
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        assert_eq!(saved.period, "102026");
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&saved)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let confirmed = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
        assert_eq!(confirmed.month, 10);
        assert_eq!(confirmed.tax_36_total_amount_payable, 0.0);
        assert_eq!(confirmed.submission_filename.as_deref(), Some(iaf.as_str()));
    }

    #[test]
    fn confirm_1601c_accepts_live_put_to_wal_delay() {
        use crate::filing_queue::mandatory_lab_1601c_october_2026_draft;
        use crate::forms::FilingStatus;

        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_lab_1601c(&db, mandatory_lab_1601c_october_2026_draft());
        overwrite_1601c_generation_timestamps(
            &db,
            &submitted,
            "2026-09-11T15:09:54+08:00",
            "2026-09-11T15:17:25+08:00",
        );

        let confirmation = BirReceiptConfirmation {
            filename: "00000000000000-1601Cv2018-102026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 11).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 13, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "live 102026 receipt".to_string(),
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&saved)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let confirmed = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
    }

    #[test]
    fn confirm_1601c_retries_after_saved_receipt_was_ignored() {
        use crate::filing_queue::mandatory_lab_1601c_october_2026_draft;
        use crate::forms::FilingStatus;

        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_lab_1601c(&db, mandatory_lab_1601c_october_2026_draft());
        overwrite_1601c_generation_timestamps(
            &db,
            &submitted,
            "2026-09-12T15:09:54+08:00",
            "2026-09-12T15:17:25+08:00",
        );

        let confirmation = BirReceiptConfirmation {
            filename: "00000000000000-1601Cv2018-102026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 11).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 13, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "prior-day receipt".to_string(),
            raw_html: None,
        };
        let (saved, _) = db.save_submission_receipt(&confirmation).unwrap();
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&saved)
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );

        overwrite_1601c_generation_timestamps(
            &db,
            &submitted,
            "2026-09-11T15:09:54+08:00",
            "2026-09-11T15:17:25+08:00",
        );
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&saved)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let confirmed = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
    }

    /// An imported return's receipt number is another computer's: a new mail
    /// stored here under that number still confirms its own return.
    #[test]
    fn an_imported_returns_receipt_number_does_not_spend_a_new_1601c_mail() {
        use crate::filing_queue::mandatory_lab_1601c_october_2026_draft;
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut imported = mandatory_lab_1601c_october_2026_draft();
        imported.month = 9;
        submit_lab_1601c(&db, imported);
        db.conn
            .execute(
                "UPDATE form_drafts SET status = 'Confirmed', data_json = json_set(data_json,
                     '$.status', 'Confirmed', '$.receipt_id', 1,
                     '$.confirmed_at', '2026-10-05T08:00:00+08:00')",
                [],
            )
            .unwrap();
        let submitted = submit_lab_1601c(&db, mandatory_lab_1601c_october_2026_draft());
        overwrite_1601c_generation_timestamps(
            &db,
            &submitted,
            "2026-09-11T15:09:54+08:00",
            "2026-09-11T15:17:25+08:00",
        );
        let (receipt, _) = db
            .save_submission_receipt(&BirReceiptConfirmation {
                filename: "00000000000000-1601Cv2018-102026.xml".to_string(),
                date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, 11).unwrap(),
                time_received: chrono::NaiveTime::from_hms_opt(15, 20, 0).unwrap(),
                source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
                raw_text: "a new mail".to_string(),
                raw_html: None,
            })
            .unwrap();
        assert_eq!(receipt.id, Some(1));
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
    }

    /// #860 box 7: the amendment's receipt confirms the amendment with its own date, and the
    /// original's receipt keeps its own row and its own date. The original's receipt, read
    /// again after the amendment was sent, belongs to the older generation and confirms nothing.
    #[test]
    fn an_amendments_receipt_confirms_the_amendment_with_its_own_date() {
        use crate::filing_queue::mandatory_lab_1601c_october_2026_draft;
        use crate::forms::FilingStatus;

        let db = Database::open_in_memory_for_tests().unwrap();
        let filename = "00000000000000-1601Cv2018-102026.xml".to_string();
        let receipt_at = |day: u32, text: &str| BirReceiptConfirmation {
            filename: filename.clone(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 9, day).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 13, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: text.to_string(),
            raw_html: None,
        };

        // The original filing, confirmed by its own mail.
        let submitted = submit_lab_1601c(&db, mandatory_lab_1601c_october_2026_draft());
        overwrite_1601c_generation_timestamps(
            &db,
            &submitted,
            "2026-09-11T15:09:54+08:00",
            "2026-09-11T15:17:25+08:00",
        );
        let (original_receipt, _) = db
            .save_submission_receipt(&receipt_at(11, "original receipt"))
            .unwrap();
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&original_receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );

        // The amendment is a new generation: the confirmed return is reopened as an amended
        // copy (the row is Draft again), then queued and sent days later.
        let mut amendment_draft = mandatory_lab_1601c_october_2026_draft();
        amendment_draft.is_amended = true;
        db.conn
            .execute(
                "UPDATE form_drafts SET status = 'Draft', data_json = ?1
                 WHERE tin = ?2 AND form_code = '1601C' AND taxable_year = ?3 AND quarter = ?4",
                rusqlite::params![
                    serde_json::to_string(&amendment_draft).unwrap(),
                    amendment_draft.tin,
                    i64::from(amendment_draft.taxable_year),
                    i64::from(amendment_draft.month)
                ],
            )
            .unwrap();
        let amended = submit_lab_1601c(&db, amendment_draft);
        overwrite_1601c_generation_timestamps(
            &db,
            &amended,
            "2026-09-20T15:09:54+08:00",
            "2026-09-20T15:17:25+08:00",
        );

        // The original's mail, read again now, belongs to the older generation.
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&original_receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored,
            "an old receipt cannot confirm a newer amendment generation"
        );

        // The amendment's own mail arrives: it confirms, with its own date.
        let (amendment_receipt, is_new) = db
            .save_submission_receipt(&receipt_at(21, "amendment receipt"))
            .unwrap();
        assert!(is_new, "the amendment's mail is its own row");
        assert_ne!(amendment_receipt.id, original_receipt.id);
        assert_eq!(
            db.confirm_simulated_submission_from_receipt(&amendment_receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );

        // Both rows stand, each with its own date and its own text.
        let rows = db.get_submission_receipts_by_filename(&filename).unwrap();
        assert_eq!(rows.len(), 2, "one stored row per receipt mail");
        let original_row = db
            .get_submission_receipt_by_id(original_receipt.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(original_row.raw_text, "original receipt");
        assert_eq!(original_row.received_date, "2026-09-11");
        let amendment_row = db
            .get_submission_receipt_by_id(amendment_receipt.id.unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(amendment_row.raw_text, "amendment receipt");
        assert_eq!(amendment_row.received_date, "2026-09-21");

        let confirmed = db
            .get_1601c_draft(&amended.tin, amended.taxable_year, amended.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
    }
    #[test]
    fn authentication_evidence_only_upgrades_to_verified_and_verified_is_never_replaced() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mail = bir_receipt(13, "upgrade receipt");
        let (stored, _) = db
            .save_submission_receipt_with_email_date_and_authentication(
                &mail,
                None,
                Some(&crate::receipt_auth::ReceiptAuthenticationVerdict::default()),
            )
            .unwrap();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(stored.authentication.as_ref().unwrap()),
            crate::receipt_auth::Authenticity::NoEvidence
        );
        let verified = crate::receipt_auth::verified_bir_authentication_for_tests();
        let (upgraded, _) = db
            .save_submission_receipt_with_email_date_and_authentication(
                &mail,
                None,
                Some(&verified),
            )
            .unwrap();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(
                upgraded.authentication.as_ref().unwrap()
            ),
            crate::receipt_auth::Authenticity::Verified
        );
        let (unchanged, _) = db
            .save_submission_receipt_with_email_date_and_authentication(
                &mail,
                None,
                Some(&crate::receipt_auth::ReceiptAuthenticationVerdict::default()),
            )
            .unwrap();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(
                unchanged.authentication.as_ref().unwrap()
            ),
            crate::receipt_auth::Authenticity::Verified
        );
    }

    #[test]
    fn an_account_server_receipt_records_its_source_and_is_stored_once() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mail = bir_receipt(13, "");
        let (stored, inserted) = db
            .save_account_server_receipt("server", "account", "confirmation-1", &mail, None)
            .unwrap();
        assert!(inserted);
        assert_eq!(
            db.submission_receipt_source(stored.id.unwrap()).unwrap(),
            Some("account_server".to_string())
        );
        let mut different_body = mail.clone();
        different_body.raw_text = "must never replace the first row".to_string();
        let (again, inserted_again) = db
            .save_account_server_receipt(
                "server",
                "account",
                "confirmation-1",
                &different_body,
                None,
            )
            .unwrap();
        assert!(!inserted_again);
        assert_eq!(again.id, stored.id);
        assert_eq!(
            db.get_submission_receipt_by_id(stored.id.unwrap())
                .unwrap()
                .unwrap()
                .raw_text,
            ""
        );
    }
}
