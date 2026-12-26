//! `form_drafts` storage for every [`QueueableForm`].
//!
//! Each function mirrors its 1601C counterpart in `drafts.rs`: the same
//! status rules and the same compare-and-swap on `data_json`, so two workers
//! or a worker and the user can never both win a transition.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use super::amendment_snapshots::{
    NewAmendmentSnapshot, SnapshotPayloadSource, insert_amendment_snapshot,
};
use super::drafts::{
    AbandonedClaimRelease, abandoned_claim_audit, claim_fields_partial, claim_fields_present,
    filing_status_to_db, require_abandoned_release_reason,
};
use super::receipts::{ReceiptConfirmationOutcome, ReceiptSource, receipt_file_base};
use super::{Database, DbError, SettingsWriter, SubmissionReceipt, write_settings_in_transaction};
use crate::forms::FilingStatus;
use crate::forms::dry_run::is_dry_run;
use crate::forms::queueable::{QueueableForm, Sale};

/// Another stored return of the taxpayer has this sale's day and title number.
#[derive(Clone, PartialEq, Eq)]
pub struct SameSale {
    /// The draft's title number.
    pub field: &'static str,
    pub message: String,
    /// The two are one sale, so Check refuses. Otherwise the app cannot know
    /// it, and the filer answers at Queue.
    pub certain: bool,
    /// The other return's year and entry, which open it.
    pub at: (u16, u32),
}

/// A BIR mail that fits several Submitted returns of one file name.
#[derive(Clone, PartialEq)]
pub struct ReceiptQuestion {
    pub receipt_id: i64,
    /// When BIR received the file, as its mail says.
    pub received: String,
    pub returns: Vec<ReceiptQuestionReturn>,
}

/// One of the returns, by what tells it from the others.
#[derive(Clone, PartialEq)]
pub struct ReceiptQuestionReturn {
    pub draft_id: i64,
    /// The sale's other side ("buyer" or "seller") and its name.
    pub party: Option<(&'static str, String)>,
    pub amount: Option<f64>,
    pub submitted_at: Option<String>,
}

/// When BIR received the file: Philippine time, as the mail says it.
fn receipt_time(
    receipt: &SubmissionReceipt,
) -> Result<chrono::DateTime<chrono::FixedOffset>, DbError> {
    use chrono::TimeZone;
    let text = format!("{}T{}", receipt.received_date, receipt.received_time);
    let naive =
        chrono::NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M:%S").map_err(|error| {
            DbError::Other(format!(
                "Receipt has an invalid received timestamp: {error}"
            ))
        })?;
    chrono::FixedOffset::east_opt(8 * 3600)
        .ok_or_else(|| DbError::Other("UTC+08:00 offset is unavailable".to_string()))?
        .from_local_datetime(&naive)
        .single()
        .ok_or_else(|| DbError::Other("Receipt received timestamp is ambiguous".to_string()))
}

/// Result of claiming one exact queued generation before PUT.
pub enum ClaimQueueableResult<F> {
    Claimed {
        draft: F,
        token: String,
    },
    Rejected {
        draft: F,
        errors: Vec<(String, String)>,
    },
    Superseded,
}

/// The filed return an amendment was copied from, as it was then: its first
/// save goes ahead only while the stored row is still exactly that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmendmentBase {
    pub status: FilingStatus,
    pub updated_at: String,
}

/// Result of [`Database::revert_queueable_for_amendment`].
#[derive(Debug, Clone)]
pub struct RevertedForAmendment<F> {
    /// The editable Draft now stored under the same key.
    pub draft: F,
    pub previous_status: FilingStatus,
    /// `amendment_snapshots.id` when the return had reached BIR.
    pub snapshot_id: Option<i64>,
    /// True when the form's "Amended Return?" item was set to Yes.
    pub marked_amended: bool,
}

/// The plaintext BIR received for `draft`: the stored bytes when present,
/// else a rebuild from its frozen field map (returns queued before the
/// plaintext was stored), else nothing.
fn sent_payload<F: QueueableForm>(draft: &F) -> (Option<String>, SnapshotPayloadSource) {
    if let Some(payload) = &draft.lifecycle().submitted_payload {
        return (Some(payload.clone()), SnapshotPayloadSource::Stored);
    }
    let rebuilt = draft
        .official_layout()
        .ok()
        .and_then(|layout| crate::official_xml::write(&layout, &draft.field_map()).ok());
    match rebuilt {
        Some(xml) => (Some(xml), SnapshotPayloadSource::Regenerated),
        None => (None, SnapshotPayloadSource::Unavailable),
    }
}

fn errors_summary(errors: &[(String, String)]) -> String {
    errors
        .iter()
        .map(|(field, message)| format!("{field}: {message}"))
        .collect::<Vec<_>>()
        .join("; ")
}

type Row = (i64, String, String);

fn select_row(
    tx: &rusqlite::Connection,
    form_code: &str,
    tin: &str,
    taxable_year: u16,
    period: i64,
) -> Result<Option<Row>, DbError> {
    Ok(tx
        .query_row(
            "SELECT id, data_json, status FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3 AND quarter = ?4",
            params![tin, form_code, i64::from(taxable_year), period],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Annual and open-ended forms saved by their pre-generic editors stored a
/// NULL `quarter` (the period lives in `period_key`). Give such a row this
/// form's period column so every generic lookup finds it and it is updated
/// in place instead of duplicated.
fn adopt_legacy_null_period_row(
    tx: &rusqlite::Connection,
    form_code: &str,
    tin: &str,
    taxable_year: u16,
    period: i64,
    period_key: &str,
) -> Result<(), DbError> {
    tx.execute(
        "UPDATE form_drafts SET quarter = ?4
         WHERE id = (
             SELECT id FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3
               AND quarter IS NULL AND period_key = ?5
             ORDER BY updated_at DESC, id DESC
             LIMIT 1
         )
         AND NOT EXISTS (
             SELECT 1 FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3 AND quarter = ?4
         )",
        params![tin, form_code, i64::from(taxable_year), period, period_key],
    )?;
    Ok(())
}

/// Refusal when a re-keyed save would land on another return's Draft.
pub const REKEY_COLLISION_MESSAGE: &str =
    "Another draft already uses this date; open it from the library";

/// When `draft` was loaded or saved as row `draft.draft_id()` and its period
/// key has since changed (e.g. the 2200 Item 1 day or a transaction date),
/// move that row to the new key so exactly one Draft remains.
///
/// Returns `Ok(Some(id))` when the row was moved, `Ok(None)` when the normal
/// upsert should proceed. A non-Draft previous row is never touched, and an
/// existing Draft at the new key that belongs to another row is refused.
fn move_rekeyed_draft<F: QueueableForm>(
    tx: &Transaction<'_>,
    draft: &F,
    target: Option<&Row>,
    period: i64,
    period_key: &str,
    status: &str,
) -> Result<Option<(i64, String)>, DbError> {
    let Some(previous_id) = draft.draft_id() else {
        return Ok(None);
    };
    if let Some((target_id, _, target_status)) = target {
        if *target_id == previous_id {
            return Ok(None);
        }
        if target_status == "Draft" {
            return Err(DbError::Other(REKEY_COLLISION_MESSAGE.to_string()));
        }
        // A queued or filed row at the new key: the normal path refuses it.
        return Ok(None);
    }
    let previous: Option<(String, String, String)> = tx
        .query_row(
            "SELECT tin, status, data_json FROM form_drafts WHERE id = ?1 AND form_code = ?2",
            params![previous_id, F::FORM_CODE],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((previous_tin, previous_status, previous_json)) = previous else {
        return Ok(None);
    };
    if previous_tin != draft.tin() || previous_status != "Draft" {
        return Ok(None);
    }
    let stored: F = serde_json::from_str(&previous_json)?;
    if !stored.lifecycle().is_editable() {
        return Ok(None);
    }
    let mut moved = draft.clone();
    moved.set_draft_id(Some(previous_id));
    let updated = tx.execute(
        "UPDATE form_drafts
         SET taxable_year = ?1, quarter = ?2, period_key = ?3, status = ?4,
             data_json = ?5, updated_at = datetime('now')
         WHERE id = ?6 AND status = 'Draft' AND data_json = ?7",
        params![
            i64::from(draft.taxable_year()),
            period,
            period_key,
            status,
            serde_json::to_string(&moved)?,
            previous_id,
            previous_json
        ],
    )?;
    if updated != 1 {
        return Err(DbError::Other(format!(
            "{} draft changed before the save completed",
            F::FORM_CODE
        )));
    }
    Ok(Some((previous_id, previous_json.to_string())))
}

impl Database {
    pub fn get_queueable_draft<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
    ) -> Result<Option<F>, DbError> {
        let raw: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, data_json FROM form_drafts
                 WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3 AND quarter = ?4",
                params![tin, F::FORM_CODE, i64::from(taxable_year), period],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        raw.map(|(id, json)| {
            let mut draft: F = serde_json::from_str(&json)?;
            draft.set_draft_id(Some(id));
            Ok(draft)
        })
        .transpose()
    }

    /// Every stored `F` return of a TIN and year, each with its period
    /// column (an entry-numbered form's entry, a transaction's `MMDD`), in
    /// one read.
    pub fn list_queueable_drafts<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
    ) -> Result<Vec<(i64, F)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, quarter, data_json FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3
             ORDER BY quarter",
        )?;
        let rows = stmt.query_map(params![tin, F::FORM_CODE, i64::from(taxable_year)], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut drafts = Vec::new();
        for row in rows {
            let (id, period, json) = row?;
            let mut draft: F = serde_json::from_str(&json)?;
            draft.set_draft_id(Some(id));
            drafts.push((period.unwrap_or(0), draft));
        }
        Ok(drafts)
    }

    /// Whether another stored return of the taxpayer is for `draft`'s sale:
    /// BIR's program names a 1606 or 1706 by the sale's date and title number.
    /// Every year's returns are read: a December sale can be filed under
    /// either year. One that cannot be read is no sale to compare.
    ///
    /// Never compared: the draft's own row, which a return sent again or
    /// amended in the app keeps, and a return marked Amended on either side.
    /// It is one sale when the title is a real one and the other party is the
    /// same too. With another party or tax declaration, or without a title
    /// ("NA"), it can be a second sale; and a return that was sent and is not
    /// confirmed may have been refused.
    pub fn same_sale<F: QueueableForm>(&self, draft: &F) -> Result<Option<SameSale>, DbError> {
        let Some(sale) = draft
            .sale()
            .filter(|sale| !sale.amended && !sale.title.trim().is_empty())
        else {
            return Ok(None);
        };
        let mut stmt = self.conn.prepare(
            "SELECT id, quarter, data_json FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 ORDER BY id",
        )?;
        let rows = stmt.query_map(params![draft.tin(), F::FORM_CODE], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<u32>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut found: Option<(bool, Sale, F, u32)> = None;
        for row in rows {
            let (id, entry, json) = row?;
            let Ok(stored) = serde_json::from_str::<F>(&json) else {
                continue;
            };
            let own = match draft.draft_id() {
                Some(own) => id == own,
                None => {
                    (stored.taxable_year(), stored.filing_period())
                        == (draft.taxable_year(), draft.filing_period())
                }
            };
            let Some(other) = stored.sale().filter(|other| {
                !own && !other.amended
                    && !other.title.trim().is_empty()
                    && other.date == sale.date
                    && other.title_key() == sale.title_key()
            }) else {
                continue;
            };
            let certain =
                sale.is_surely(&other) && stored.lifecycle().status != FilingStatus::Submitted;
            // The one that is surely this sale is the one to name.
            if found.as_ref().is_none_or(|(sure, ..)| certain && !sure) {
                found = Some((certain, other, stored, entry.unwrap_or(0)));
            }
        }
        let Some((certain, other, stored, entry)) = found else {
            return Ok(None);
        };
        let (month, day, year) = sale.date;
        let mut message = format!(
            "Another {} return for {month:02}/{day:02}/{year}",
            F::FORM_CODE
        );
        if stored.taxable_year() != draft.taxable_year() {
            message += &format!(", in the returns of {},", stored.taxable_year());
        }
        message += &match sale.title_key() {
            Some(_) => format!(" has title number {}", sale.title.trim()),
            None => " has no title number either".to_string(),
        };
        if certain {
            message += " and the same buyer and seller. Open that return, or type this sale's own title number.";
        } else {
            message += ".";
            let differs = sale.differs(&other);
            if !differs.is_empty() {
                message += &format!(" {differs}");
            }
            if stored.lifecycle().status == FilingStatus::Submitted {
                message += " That one was sent and is not confirmed yet.";
            }
            if receipt_file_base(&draft.submission_filename())
                == receipt_file_base(&stored.submission_filename())
            {
                message += " Both returns get the same file name at BIR.";
            }
            message += " Continue if this is another sale, or the same one sent again.";
        }
        Ok(Some(SameSale {
            field: "tct_number",
            message,
            certain,
            at: (stored.taxable_year(), entry),
        }))
    }

    /// Save an editable Draft. A queued or filed snapshot is never replaced.
    pub fn save_queueable_draft<F: QueueableForm>(&self, draft: &F) -> Result<i64, DbError> {
        self.save_queueable_draft_with_settings(draft, None)
    }

    /// Save an editable Draft and transactional settings rows in one commit.
    pub(crate) fn save_queueable_draft_with_settings<F: QueueableForm>(
        &self,
        draft: &F,
        settings_writer: SettingsWriter<'_>,
    ) -> Result<i64, DbError> {
        if !draft.lifecycle().is_editable() {
            return Err(DbError::Other(format!(
                "Only an editable Draft {} return may use the draft save path",
                F::FORM_CODE
            )));
        }
        self.upsert_from_draft(draft, "Draft", settings_writer)
    }

    /// save-009: true when the form runs the official guard, its Amended
    /// Return is No, and a filed original of the same return exists.
    pub fn amended_return_required<F: QueueableForm>(&self, draft: &F) -> Result<bool, DbError> {
        if draft.amended_return_answer() != Some(false) {
            return Ok(false);
        }
        self.has_filed_original(
            draft.tin(),
            F::FORM_CODE,
            draft.taxable_year(),
            &draft.filing_period().to_period_key(),
            draft.draft_id(),
        )
    }

    /// Persist the exact reviewed queue snapshot after revalidating it.
    pub fn save_queued_queueable<F: QueueableForm>(&self, draft: &F) -> Result<i64, DbError> {
        crate::transport::refuse_queue_when_unavailable()?;
        if !matches!(draft.lifecycle().status, FilingStatus::Queued) {
            return Err(DbError::Other(format!(
                "Only a queued {} return can be saved through the submission path",
                F::FORM_CODE
            )));
        }
        if self.amended_return_required(draft)? {
            return Err(DbError::AmendedReturnRequired);
        }
        if let Some(same) = self.same_sale(draft)?.filter(|same| same.certain) {
            return Err(DbError::Other(same.message));
        }
        let mut verified = draft.clone();
        verified
            .revalidate_queued_before_submission()
            .map_err(|errors| {
                DbError::Other(format!(
                    "Queued {} return failed queue revalidation: {}",
                    F::FORM_CODE,
                    errors_summary(&errors)
                ))
            })?;
        self.upsert_from_draft(&verified, "Queued", None)
    }

    /// Write `draft` with `status` over an existing Draft row, or insert it.
    fn upsert_from_draft<F: QueueableForm>(
        &self,
        draft: &F,
        status: &str,
        settings_writer: SettingsWriter<'_>,
    ) -> Result<i64, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let json = serde_json::to_string(draft)?;
        let period = draft.period_column();
        let period_key = draft.filing_period().to_period_key();
        adopt_legacy_null_period_row(
            &tx,
            F::FORM_CODE,
            draft.tin(),
            draft.taxable_year(),
            period,
            &period_key,
        )?;
        let target = select_row(&tx, F::FORM_CODE, draft.tin(), draft.taxable_year(), period)?;
        if let Some((moved, stored_json)) =
            move_rekeyed_draft(&tx, draft, target.as_ref(), period, &period_key, status)?
        {
            if let Some(write_settings) = settings_writer {
                let writes =
                    write_settings(moved, Some(stored_json.as_str())).map_err(DbError::Other)?;
                write_settings_in_transaction(&tx, writes)?;
            }
            tx.commit()?;
            let _ = self.request_google_calendar_sync();
            return Ok(moved);
        }
        let mut stored_json = None;
        let id = match target {
            Some((id, raw_json, db_status)) => {
                stored_json = Some(raw_json.clone());
                let stored: F = serde_json::from_str(&raw_json)?;
                if db_status != "Draft" || !stored.lifecycle().is_editable() {
                    return Err(DbError::Other(format!(
                        "A queued or filed {} snapshot must be canceled back to Draft before it can be replaced",
                        F::FORM_CODE
                    )));
                }
                let updated = tx.execute(
                    "UPDATE form_drafts
                     SET status = ?1, data_json = ?2, period_key = ?3, updated_at = datetime('now')
                     WHERE id = ?4 AND status = 'Draft' AND data_json = ?5",
                    params![status, json, period_key, id, raw_json],
                )?;
                if updated != 1 {
                    return Err(DbError::Other(format!(
                        "{} draft changed before the save completed",
                        F::FORM_CODE
                    )));
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        draft.tin(),
                        F::FORM_CODE,
                        i64::from(draft.taxable_year()),
                        period,
                        period_key,
                        status,
                        json
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        // Record the row id inside the stored JSON so a later load and a
        // re-keyed save can name the row it came from.
        if draft.draft_id() != Some(id) {
            let mut stamped = draft.clone();
            stamped.set_draft_id(Some(id));
            tx.execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
                params![serde_json::to_string(&stamped)?, id],
            )?;
        }
        if let Some(write_settings) = settings_writer {
            let writes = write_settings(id, stored_json.as_deref()).map_err(DbError::Other)?;
            write_settings_in_transaction(&tx, writes)?;
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(id)
    }

    /// CAS-replace an unclaimed queue generation with a retry update or a
    /// return to Draft. The caller names the exact generation it loaded.
    pub(crate) fn replace_unclaimed_queued_queueable<F: QueueableForm>(
        &self,
        replacement: &F,
        expected_fingerprint: &Option<String>,
        expected_next_retry_at: &Option<String>,
        expected_submission_attempts: u32,
    ) -> Result<bool, DbError> {
        let mut replacement = replacement.clone();
        let status = replacement.lifecycle().status.clone();
        if !matches!(status, FilingStatus::Draft | FilingStatus::Queued) {
            return Err(DbError::Other(format!(
                "An unclaimed {} queue generation may only remain Queued or return to Draft",
                F::FORM_CODE
            )));
        }
        if matches!(status, FilingStatus::Queued) {
            if &replacement.lifecycle().queued_submission_fingerprint != expected_fingerprint {
                return Err(DbError::Other(format!(
                    "A retry update cannot change the reviewed {} queue fingerprint",
                    F::FORM_CODE
                )));
            }
            replacement
                .revalidate_queued_before_submission()
                .map_err(|errors| {
                    DbError::Other(format!(
                        "A retry update cannot persist invalid {} submission fields: {}",
                        F::FORM_CODE,
                        errors_summary(&errors)
                    ))
                })?;
        }
        if !replacement.lifecycle().is_unclaimed() {
            return Err(DbError::Other(format!(
                "An unclaimed {} replacement cannot carry a network claim",
                F::FORM_CODE
            )));
        }

        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) = select_row(
            &tx,
            F::FORM_CODE,
            replacement.tin(),
            replacement.taxable_year(),
            replacement.period_column(),
        )?
        else {
            return Ok(false);
        };
        let current: F = serde_json::from_str(&raw_json)?;
        let lifecycle = current.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || !lifecycle.is_unclaimed()
            || &lifecycle.queued_submission_fingerprint != expected_fingerprint
            || &lifecycle.next_retry_at != expected_next_retry_at
            || lifecycle.submission_attempts != expected_submission_attempts
        {
            return Ok(false);
        }
        let json = serde_json::to_string(&replacement)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = ?1, data_json = ?2, updated_at = datetime('now')
             WHERE id = ?3 AND status = 'Queued' AND data_json = ?4",
            params![
                filing_status_to_db(&replacement.lifecycle().status),
                json,
                id,
                raw_json
            ],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(true)
    }

    /// Cancel one exact queue generation back to Draft. Claimed rows are
    /// refused except a restore-held claim that never reached the upload: the
    /// worker can never send it, so the same confirmed release is its cancel.
    pub fn cancel_queued_queueable<F: QueueableForm>(&self, queued: &F) -> Result<F, DbError> {
        let lifecycle = queued.lifecycle();
        let restore_held_before_upload = matches!(lifecycle.status, FilingStatus::Queued)
            && lifecycle.restored_send_hold
            && !lifecycle.is_unclaimed()
            && lifecycle.submission_put_started_at.is_none()
            && lifecycle.relay_pending.is_none();
        if restore_held_before_upload {
            return match self.release_abandoned_claimed_queueable::<F>(
                queued.tin(),
                queued.taxable_year(),
                crate::forms::queueable::period_column(&queued.filing_period()),
                crate::db::ABANDONED_CLAIM_RELEASE_REASON,
            )? {
                crate::db::AbandonedClaimRelease::Released { draft, .. } => Ok(draft),
                crate::db::AbandonedClaimRelease::AlreadyClear {
                    draft: Some(draft), ..
                } => Ok(draft),
                crate::db::AbandonedClaimRelease::AlreadyClear { draft: None, .. } => {
                    Err(DbError::Other(format!(
                        "{} submission changed before the restore-held cancel",
                        F::FORM_CODE
                    )))
                }
            };
        }
        if !matches!(queued.lifecycle().status, FilingStatus::Queued)
            || !queued.lifecycle().is_unclaimed()
        {
            return Err(DbError::Other(format!(
                "Only an unclaimed queued {} snapshot can be canceled",
                F::FORM_CODE
            )));
        }
        let mut verified = queued.clone();
        verified
            .revalidate_queued_before_submission()
            .map_err(|errors| {
                DbError::Other(format!(
                    "Only the exact reviewed {} queue snapshot can be canceled: {}",
                    F::FORM_CODE,
                    errors_summary(&errors)
                ))
            })?;
        let lifecycle = verified.lifecycle().clone();
        let mut draft = verified;
        draft.lifecycle_mut().revert_to_draft();
        if !self.replace_unclaimed_queued_queueable(
            &draft,
            &lifecycle.queued_submission_fingerprint,
            &lifecycle.next_retry_at,
            lifecycle.submission_attempts,
        )? {
            return Err(DbError::Other(format!(
                "{} submission has already started or the queue generation changed",
                F::FORM_CODE
            )));
        }
        Ok(draft)
    }

    /// The user's "Revert to Draft" (D7A + D8A). One editable record per
    /// period remains.
    ///
    /// - Queued (unclaimed): plain revert; nothing reached BIR.
    /// - Submitted or Confirmed: keep a read-only snapshot of what BIR
    ///   received, revert, set "Amended Return?" to Yes, and save the Draft
    ///   under the same key.
    /// - Paid or Draft: refused.
    ///
    /// Everything happens in one transaction; on any error nothing changes.
    pub fn revert_queueable_for_amendment<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
    ) -> Result<RevertedForAmendment<F>, DbError> {
        self.revert_queueable_inner(tin, taxable_year, period, None, None, None)
    }

    /// An amendment's first save, in ONE transaction: the user's revert of
    /// the filed return (kept byte for byte as its amendment snapshot) and
    /// `amended` written in its row. Refused, with nothing changed, when the
    /// row is no longer the filed return `base` describes.
    pub fn save_queueable_amendment<F: QueueableForm>(
        &self,
        amended: &F,
        base: &AmendmentBase,
    ) -> Result<i64, DbError> {
        self.save_queueable_amendment_with_settings(amended, base, None)
    }

    /// An amendment's first save plus transactional settings rows.
    #[doc(hidden)]
    pub fn save_queueable_amendment_with_settings<F: QueueableForm>(
        &self,
        amended: &F,
        base: &AmendmentBase,
        settings_writer: SettingsWriter<'_>,
    ) -> Result<i64, DbError> {
        let reverted = self.revert_queueable_inner(
            amended.tin(),
            amended.taxable_year(),
            amended.period_column(),
            Some(base),
            Some(amended),
            settings_writer,
        )?;
        reverted
            .draft
            .draft_id()
            .ok_or_else(|| DbError::Other(format!("{} amendment has no row", F::FORM_CODE)))
    }

    fn revert_queueable_inner<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        base: Option<&AmendmentBase>,
        replacement: Option<&F>,
        settings_writer: SettingsWriter<'_>,
    ) -> Result<RevertedForAmendment<F>, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Err(DbError::Other(format!(
                "No {} return exists for this period",
                F::FORM_CODE
            )));
        };
        let current: F = serde_json::from_str(&raw_json)?;
        let previous_status = current.lifecycle().status.clone();
        if let Some(base) = base
            && (base.status != previous_status || base.updated_at != current.lifecycle().updated_at)
        {
            return Err(DbError::Other(format!(
                "The filed {} return changed since this amendment began; open it again and amend that",
                F::FORM_CODE
            )));
        }
        if db_status != filing_status_to_db(&previous_status) {
            return Err(DbError::Other(format!(
                "{} return status is inconsistent ({db_status} row, {previous_status:?} data); refusing to revert",
                F::FORM_CODE
            )));
        }
        if !crate::forms::queueable::can_user_revert(&previous_status) {
            return Err(DbError::Other(match previous_status {
                FilingStatus::Paid => {
                    format!("A Paid {} return cannot be reverted to Draft", F::FORM_CODE)
                }
                _ => format!("This {} return is already a Draft", F::FORM_CODE),
            }));
        }
        if !current.lifecycle().is_unclaimed() {
            return Err(DbError::Other(format!(
                "{} submission is in progress; wait for it to finish before reverting",
                F::FORM_CODE
            )));
        }

        let mut draft = current.clone();
        let mut snapshot_id = None;
        let mut marked_amended = false;
        // A dry run reached nobody: it is no original to amend. It goes back
        // to a plain Draft, as a cancelled queue does (no snapshot, no
        // amended mark), and is sent again as the original.
        let dry_run = is_dry_run(&previous_status, current.lifecycle().submitted_dry_run);
        if dry_run && replacement.is_some() {
            return Err(DbError::Other(format!(
                "Test send: not filed. Nothing reached the BIR. This {} return has no filed original to amend",
                F::FORM_CODE
            )));
        }
        if !dry_run
            && matches!(
                previous_status,
                FilingStatus::Submitted | FilingStatus::Confirmed
            )
        {
            let lifecycle = current.lifecycle();
            let (xml, source) = sent_payload(&current);
            let period_key = current.filing_period().to_period_key();
            snapshot_id = Some(insert_amendment_snapshot(
                &tx,
                &NewAmendmentSnapshot {
                    form_code: F::FORM_CODE,
                    tin: current.tin(),
                    taxable_year: current.taxable_year(),
                    period_key: &period_key,
                    status_at_revert: filing_status_to_db(&previous_status),
                    submitted_at: lifecycle.submitted_at.as_deref(),
                    confirmed_at: lifecycle.confirmed_at.as_deref(),
                    receipt_id: lifecycle.receipt_id,
                    submission_filename: lifecycle.submission_filename.as_deref(),
                    submitted_xml: xml.as_deref(),
                    payload_source: source,
                    draft_json: &raw_json,
                },
            )?);
            draft.lifecycle_mut().revert_to_draft();
            marked_amended = draft.mark_amended();
        } else {
            draft.lifecycle_mut().revert_to_draft();
        }
        draft.set_draft_id(Some(id));

        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Draft', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = ?3 AND data_json = ?4",
            params![json, id, db_status, raw_json],
        )?;
        if updated != 1 {
            return Err(DbError::Other(format!(
                "{} return changed before the revert completed",
                F::FORM_CODE
            )));
        }
        // An amendment's first save writes it over the reverted Draft in the
        // same transaction: a failure leaves the filed return as it was.
        if let Some(amended) = replacement {
            if !amended.lifecycle().is_editable() {
                return Err(DbError::Other(format!(
                    "Only a Draft {} amendment may be saved",
                    F::FORM_CODE
                )));
            }
            let mut amended = amended.clone();
            amended.set_draft_id(Some(id));
            tx.execute(
                "UPDATE form_drafts SET status = 'Draft', data_json = ?1, updated_at = datetime('now')
                 WHERE id = ?2",
                params![serde_json::to_string(&amended)?, id],
            )?;
            draft = amended;
        }
        if let Some(write_settings) = settings_writer {
            let writes = write_settings(id, Some(raw_json.as_str())).map_err(DbError::Other)?;
            write_settings_in_transaction(&tx, writes)?;
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(RevertedForAmendment {
            draft,
            previous_status,
            snapshot_id,
            marked_amended,
        })
    }

    /// Human-confirmed release of a claimed queue snapshot back to Draft.
    pub fn release_abandoned_claimed_queueable<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        reason: &str,
    ) -> Result<AbandonedClaimRelease<F>, DbError> {
        require_abandoned_release_reason(reason)?;
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(AbandonedClaimRelease::AlreadyClear {
                previous_status: None,
                draft: None,
                reason: reason.to_string(),
            });
        };
        let current: F = serde_json::from_str(&raw_json)?;
        let lifecycle = current.lifecycle();
        let claimed = claim_fields_present(
            &lifecycle.submission_claim_token,
            &lifecycle.submission_claimed_at,
        );
        let partial = claim_fields_partial(
            &lifecycle.submission_claim_token,
            &lifecycle.submission_claimed_at,
        );
        if matches!(lifecycle.status, FilingStatus::Draft)
            && db_status == "Draft"
            && !claimed
            && !partial
        {
            return Ok(AbandonedClaimRelease::AlreadyClear {
                previous_status: Some(FilingStatus::Draft),
                draft: Some(current),
                reason: reason.to_string(),
            });
        }
        if matches!(
            lifecycle.status,
            FilingStatus::Submitted | FilingStatus::Confirmed | FilingStatus::Paid
        ) || matches!(db_status.as_str(), "Submitted" | "Confirmed" | "Paid")
        {
            return Err(DbError::Other(format!(
                "Will not release a {} claim that is already Submitted, Confirmed, or Paid",
                F::FORM_CODE
            )));
        }
        if partial {
            return Err(DbError::Other(format!(
                "{} claim metadata is incomplete; refusing to wipe an unknown filing state",
                F::FORM_CODE
            )));
        }
        if !(matches!(lifecycle.status, FilingStatus::Queued) && db_status == "Queued" && claimed) {
            return Err(DbError::Other(format!(
                "{} is not an abandoned claimed queue snapshot; unclaimed queues are canceled instead",
                F::FORM_CODE
            )));
        }
        let previous_claimed_at = lifecycle.submission_claimed_at.clone();
        let mut draft = current;
        draft.lifecycle_mut().revert_to_draft();
        draft.lifecycle_mut().submission_error = Some(abandoned_claim_audit(reason));
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Draft', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Err(DbError::Other(format!(
                "{} claim changed before abandoned-claim release completed",
                F::FORM_CODE
            )));
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(AbandonedClaimRelease::Released {
            previous_status: FilingStatus::Queued,
            previous_claim_present: true,
            previous_claimed_at,
            draft,
            reason: reason.to_string(),
        })
    }

    /// A person's answer "The email came" for a claimed queued return whose
    /// send ended with an unknown outcome: the BIR's confirmation arrived, so
    /// the return is Submitted as a real send (not a dry run), with its IAF
    /// filename (the stored one, else the one the worker sends under), the
    /// claim cleared and no relay receipt. Only a person's answer reaches this
    /// (the app's `resolve_unknown_send`); the worker finishes its own sends
    /// with [`Self::finish_claimed_queueable_submission`], which checks its
    /// token. One transaction, compare-and-swap on the stored JSON; refused
    /// unless the stored return is Queued with a complete claim.
    pub fn mark_claimed_queueable_received<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
    ) -> Result<F, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Err(DbError::Other(format!(
                "No {} return exists for this period",
                F::FORM_CODE
            )));
        };
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || !claim_fields_present(
                &lifecycle.submission_claim_token,
                &lifecycle.submission_claimed_at,
            )
        {
            return Err(DbError::Other(format!(
                "Only a {} whose send has an unknown outcome can be marked as received",
                F::FORM_CODE
            )));
        }
        let filename = lifecycle
            .submission_filename
            .clone()
            .unwrap_or_else(|| draft.submission_filename());
        draft
            .lifecycle_mut()
            .transition_to_submitted_by_answer(filename);
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Submitted', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Err(DbError::Other(format!(
                "{} changed before it could be marked as received",
                F::FORM_CODE
            )));
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(draft)
    }

    /// Atomically revalidate and claim the exact queued generation right
    /// before PUT. The worker opens the SFTP session first, so a connect or
    /// login failure stays unclaimed.
    pub fn claim_queued_queueable<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        expected_fingerprint: &Option<String>,
        expected_next_retry_at: &Option<String>,
        expected_submission_attempts: u32,
    ) -> Result<ClaimQueueableResult<F>, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(ClaimQueueableResult::Superseded);
        };
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || !lifecycle.is_unclaimed()
            || &lifecycle.queued_submission_fingerprint != expected_fingerprint
            || &lifecycle.next_retry_at != expected_next_retry_at
            || lifecycle.submission_attempts != expected_submission_attempts
        {
            return Ok(ClaimQueueableResult::Superseded);
        }

        if let Err(errors) = draft.revalidate_queued_before_submission() {
            let rejected_json = serde_json::to_string(&draft)?;
            let updated = tx.execute(
                "UPDATE form_drafts SET status = 'Draft', data_json = ?1, updated_at = datetime('now')
                 WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
                params![rejected_json, id, raw_json],
            )?;
            if updated != 1 {
                return Ok(ClaimQueueableResult::Superseded);
            }
            tx.commit()?;
            return Ok(ClaimQueueableResult::Rejected { draft, errors });
        }

        let token = uuid::Uuid::new_v4().to_string();
        draft
            .lifecycle_mut()
            .claim(token.clone(), chrono::Utc::now());
        let claimed_json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![claimed_json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(ClaimQueueableResult::Superseded);
        }
        tx.commit()?;
        Ok(ClaimQueueableResult::Claimed { draft, token })
    }

    /// Record that PUT is about to start for the claim holder.
    pub fn mark_claimed_queueable_put_started<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        claim_token: &str,
    ) -> Result<bool, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(false);
        };
        if db_status != "Queued" {
            return Ok(false);
        }
        let mut draft: F = serde_json::from_str(&raw_json)?;
        if draft.lifecycle().submission_claim_token.as_deref() != Some(claim_token) {
            return Ok(false);
        }
        if draft.lifecycle().submission_put_started_at.is_none() {
            draft.lifecycle_mut().submission_put_started_at = Some(chrono::Utc::now().to_rfc3339());
        }
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    /// Keep (`Some`) or clear (`None`) the relay's pending send on a return
    /// this worker claimed ([`crate::forms::queueable::SubmissionLifecycle::relay_pending`]).
    /// `false` when the claim is no longer `claim_token`'s.
    pub(crate) fn note_claimed_queueable_relay_pending<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        claim_token: &str,
        pending: Option<&str>,
    ) -> Result<bool, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(false);
        };
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || lifecycle.submission_claim_token.as_deref() != Some(claim_token)
            || lifecycle.submission_claimed_at.is_none()
        {
            return Ok(false);
        }
        match pending {
            Some(note) => draft.lifecycle_mut().relay_pending = Some(note.to_owned()),
            None => draft.lifecycle_mut().drop_relay_pending(),
        }
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    /// Record the relay's answer on a restore-held row whose local claim is absent.
    /// The row must still be the exact unclaimed row the worker read (`pending` is its
    /// relay evidence); a user release or requeue changes that and makes this write fail.
    pub(crate) fn settle_restored_unclaimed_queueable<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        pending: &str,
        note: String,
        how: crate::forms::queueable::NoReceipt,
    ) -> Result<bool, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(false);
        };
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || !lifecycle.restored_send_hold
            || lifecycle.submission_claim_token.is_some()
            || lifecycle.relay_pending.as_deref() != Some(pending)
        {
            return Ok(false);
        }
        draft.lifecycle_mut().settle_without_receipt(note, how);
        if matches!(how, crate::forms::queueable::NoReceipt::Unknown) {
            // Unknown has no transition of its own; without this the worker would ask the
            // same settled question every tick. The restore hold still stops any send.
            draft.lifecycle_mut().relay_pending = None;
        }
        let status = if matches!(draft.lifecycle().status, FilingStatus::Draft) {
            "Draft"
        } else {
            "Queued"
        };
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = ?1, data_json = ?2, updated_at = datetime('now')
             WHERE id = ?3 AND status = 'Queued' AND data_json = ?4",
            params![status, json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    /// The send of this claimed queued return did not end in a receipt: only the worker holding the claim settles it,
    /// as `how` says ([`crate::forms::queueable::NoReceipt`]: refused back to Draft with the reason, failed or held and
    /// still Queued, or unknown with the claim kept). `false` when the claim is no longer this worker's.
    pub(crate) fn release_unaccepted_claimed_queueable<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        claim_token: &str,
        note: String,
        how: crate::forms::queueable::NoReceipt,
    ) -> Result<bool, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(false);
        };
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || lifecycle.submission_claim_token.as_deref() != Some(claim_token)
            || lifecycle.submission_claimed_at.is_none()
        {
            return Ok(false);
        }
        draft.lifecycle_mut().settle_without_receipt(note, how);
        let status = if matches!(draft.lifecycle().status, FilingStatus::Draft) {
            "Draft"
        } else {
            "Queued"
        };
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = ?1, data_json = ?2, updated_at = datetime('now')
             WHERE id = ?3 AND status = 'Queued' AND data_json = ?4",
            params![status, json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    /// Recover a claim whose lease expired before PUT started.
    pub fn recover_expired_unstarted_queueable_claim<F: QueueableForm>(
        &self,
        tin: &str,
        taxable_year: u16,
        period: i64,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<bool, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) =
            select_row(&tx, F::FORM_CODE, tin, taxable_year, period)?
        else {
            return Ok(false);
        };
        if db_status != "Queued" {
            return Ok(false);
        }
        let mut draft: F = serde_json::from_str(&raw_json)?;
        let lifecycle = draft.lifecycle();
        if lifecycle.restored_send_hold {
            return Ok(false);
        }
        if !crate::filing_queue::claim_is_recoverable(
            lifecycle.submission_claimed_at.as_deref(),
            lifecycle.submission_claim_lease_until.as_deref(),
            lifecycle.submission_put_started_at.as_deref(),
            now,
        ) {
            return Ok(false);
        }
        if !draft.lifecycle_mut().release_expired_unstarted_claim(
            "Claim lease expired before PUT started; retrying the same authorized task".to_string(),
        ) {
            return Ok(false);
        }
        let json = serde_json::to_string(&draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Queued', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Ok(false);
        }
        tx.commit()?;
        crate::ipc::post_db_changed();
        Ok(true)
    }

    /// Finish a network claim as Submitted. The claim must still belong to
    /// this worker and the reviewed fields must be unchanged.
    pub(crate) fn finish_claimed_queueable_submission<F: QueueableForm>(
        &self,
        draft: &F,
        claim_token: &str,
    ) -> Result<i64, DbError> {
        if !matches!(draft.lifecycle().status, FilingStatus::Submitted) {
            return Err(DbError::Other(format!(
                "Only a Submitted {} snapshot can finish a network claim",
                F::FORM_CODE
            )));
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some((id, raw_json, db_status)) = select_row(
            &tx,
            F::FORM_CODE,
            draft.tin(),
            draft.taxable_year(),
            draft.period_column(),
        )?
        else {
            return Err(DbError::Other(format!(
                "Claimed {} draft disappeared before the network attempt finished",
                F::FORM_CODE
            )));
        };
        let existing: F = serde_json::from_str(&raw_json)?;
        let lifecycle = existing.lifecycle();
        let claim_matches = if claim_token.is_empty() {
            // A restored row can carry relay evidence without the claim that wrote it.
            // Reconciliation may finish it as Submitted, but only while it is still the
            // exact held, unclaimed row the worker read.
            lifecycle.restored_send_hold
                && lifecycle.submission_claim_token.is_none()
                && lifecycle.relay_pending.is_some()
        } else {
            lifecycle.submission_claim_token.as_deref() == Some(claim_token)
                && lifecycle.submission_claimed_at.is_some()
        };
        if db_status != "Queued"
            || !matches!(lifecycle.status, FilingStatus::Queued)
            || !claim_matches
        {
            return Err(DbError::Other(format!(
                "{} submission claim no longer belongs to this worker",
                F::FORM_CODE
            )));
        }
        if draft.lifecycle().queued_submission_fingerprint
            != lifecycle.queued_submission_fingerprint
            || draft.field_map() != existing.field_map()
        {
            return Err(DbError::Other(format!(
                "Claimed {} submission fields changed before completion",
                F::FORM_CODE
            )));
        }
        let expected_filename = existing.submission_filename();
        if draft.lifecycle().submission_filename.as_deref() != Some(expected_filename.as_str())
            || draft.lifecycle().submitted_at.is_none()
        {
            return Err(DbError::Other(format!(
                "Claimed {} submission completion did not keep the reviewed IAF filename and timestamp",
                F::FORM_CODE
            )));
        }
        let json = serde_json::to_string(draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Submitted', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Queued' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Err(DbError::Other(format!(
                "{} claim changed before submission completion was recorded",
                F::FORM_CODE
            )));
        }
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(id)
    }

    /// CAS-advance one exact Submitted snapshot to Confirmed.
    pub fn save_confirmed_queueable<F: QueueableForm>(&self, draft: &F) -> Result<i64, DbError> {
        let lifecycle = draft.lifecycle();
        if !matches!(lifecycle.status, FilingStatus::Confirmed)
            || lifecycle.confirmed_at.is_none()
            || !lifecycle.is_unclaimed()
        {
            return Err(DbError::Other(format!(
                "Only a completed {} confirmation may use the confirmation path",
                F::FORM_CODE
            )));
        }
        // The account-feed matcher owns a wider transaction around receipt
        // confirmation and feed marking. Ride it when present (SQLite refuses
        // a nested BEGIN); alone, this save still owns its transaction.
        let transaction = self
            .conn
            .is_autocommit()
            .then(|| Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate))
            .transpose()?;
        let tx: &rusqlite::Connection = match &transaction {
            Some(tx) => tx,
            None => &self.conn,
        };
        let row = match draft.draft_id() {
            Some(draft_id) => tx
                .query_row(
                    "SELECT id, data_json, status FROM form_drafts
                     WHERE id = ?1 AND form_code = ?2",
                    params![draft_id, F::FORM_CODE],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?,
            None => select_row(
                tx,
                F::FORM_CODE,
                draft.tin(),
                draft.taxable_year(),
                draft.period_column(),
            )?,
        };
        let Some((id, raw_json, db_status)) = row else {
            return Err(DbError::Other(format!(
                "Submitted {} draft disappeared before confirmation",
                F::FORM_CODE
            )));
        };
        let existing: F = serde_json::from_str(&raw_json)?;
        if db_status != "Submitted"
            || !matches!(existing.lifecycle().status, FilingStatus::Submitted)
            || existing.field_map() != draft.field_map()
        {
            return Err(DbError::Other(format!(
                "Only the exact Submitted {} snapshot can be confirmed",
                F::FORM_CODE
            )));
        }
        let json = serde_json::to_string(draft)?;
        let updated = tx.execute(
            "UPDATE form_drafts SET status = 'Confirmed', data_json = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND status = 'Submitted' AND data_json = ?3",
            params![json, id, raw_json],
        )?;
        if updated != 1 {
            return Err(DbError::Other(format!(
                "{} changed before its confirmation was recorded",
                F::FORM_CODE
            )));
        }
        if let Some(tx) = transaction {
            tx.commit()?;
        }
        let _ = self.request_google_calendar_sync();
        Ok(id)
    }

    /// The Submitted returns a receipt can be for, and whether an upload with
    /// no known outcome may be its owner too. Each has the receipt's file name
    /// (BIR echoes the base name) and was sent early enough for BIR to have
    /// answered it then. A dry run is never matched to a BIR email.
    fn receipt_candidates<F: QueueableForm>(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
    ) -> Result<(Vec<F>, bool), DbError> {
        let wanted = receipt_file_base(&receipt.filename);
        let mut found = Vec::new();
        let mut unknown = false;
        if wanted.is_empty() {
            return Ok((found, unknown));
        }
        let received = receipt_time(receipt);
        let answers = |since: Option<&str>, authorized: Option<&str>| match (&received, since) {
            (Ok(received), Some(since)) if chrono::DateTime::parse_from_rfc3339(since).is_ok() => {
                crate::filing_queue::receipt_belongs_to_this_generation(
                    *received, authorized, since,
                )
            }
            // A time that cannot be read is told when the return is chosen.
            _ => true,
        };
        let mut stmt = self.conn.prepare(
            "SELECT id, data_json FROM form_drafts
             WHERE form_code = ?1 AND status IN ('Submitted', 'Filed', 'Queued') ORDER BY id",
        )?;
        let rows = stmt.query_map(params![F::FORM_CODE], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, raw) = row?;
            let mut draft: F = serde_json::from_str(&raw)?;
            draft.set_draft_id(Some(id));
            let life = draft.lifecycle();
            let authorized = life
                .queue_authorization
                .as_ref()
                .map(|auth| auth.authorized_at.as_str());
            if life.status == FilingStatus::Queued {
                unknown |= life.submission_put_started_at.is_some()
                    && receipt_file_base(&draft.submission_filename()) == wanted
                    && answers(life.submission_put_started_at.as_deref(), authorized);
            } else if life.status == FilingStatus::Submitted
                && source.may_confirm(life.submitted_dry_run)
                && life
                    .submission_filename
                    .as_deref()
                    .is_some_and(|name| receipt_file_base(name) == wanted)
                && answers(life.submitted_at.as_deref(), authorized)
            {
                found.push(draft);
            }
        }
        Ok((found, unknown))
    }

    /// The return a receipt is for by its file name. Two returns can have one
    /// name (a day's two sales of one title): the app confirms one only when no
    /// other can be the owner, and otherwise the filer is asked.
    fn queueable_by_receipt_name<F: QueueableForm>(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
        expected_draft_id: Option<i64>,
    ) -> Result<Option<F>, DbError> {
        let (mut found, unknown) = self.receipt_candidates::<F>(receipt, source)?;
        if let Some(expected) = expected_draft_id {
            return Ok(found
                .into_iter()
                .find(|draft| draft.draft_id() == Some(expected)));
        }
        if found.len() > 1
            && !self.receipt_is_spent(receipt, source)?
            && self.receipt_mailbox_may_confirm(receipt, source)?
        {
            self.record_alert(
                Some(&receipt.tin),
                super::alert_kinds::RECEIPT_FITS_TWO_RETURNS,
                super::AlertSeverity::Warning,
                &format!("Which {} did the BIR confirm?", F::FORM_CODE),
                &format!(
                    "The BIR confirmation of {} fits {} of your {} returns. Open one of them to choose.",
                    crate::background_cron::display_received_at(
                        &receipt.received_date,
                        &receipt.received_time
                    ),
                    found.len(),
                    F::FORM_CODE
                ),
                super::AlertAction::None,
            )?;
        }
        Ok(if found.len() == 1 && !unknown {
            found.pop()
        } else {
            None
        })
    }

    /// The BIR mails that fit `draft` and another Submitted return alike, for
    /// the filer to say which one each is for.
    pub fn receipt_questions<F: QueueableForm>(
        &self,
        draft: &F,
    ) -> Result<Vec<ReceiptQuestion>, DbError> {
        let life = draft.lifecycle();
        let (Some(id), FilingStatus::Submitted, Some(name)) =
            (draft.draft_id(), &life.status, &life.submission_filename)
        else {
            return Ok(Vec::new());
        };
        let name = receipt_file_base(name);
        let mut stmt = self
            .conn
            .prepare("SELECT id, filename FROM submission_receipts ORDER BY id")?;
        let named = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut questions = Vec::new();
        for (receipt_id, filename) in named {
            if receipt_file_base(&filename) != name {
                continue;
            }
            let Some(receipt) = self.get_submission_receipt_by_id(receipt_id)? else {
                continue;
            };
            let source = ReceiptSource::BirEmail;
            let verdict = receipt.authentication.clone().unwrap_or_default();
            if crate::receipt_auth::receipt_is_authenticated(&verdict)
                != crate::receipt_auth::Authenticity::Verified
                || self.receipt_is_spent(&receipt, source)?
                || !self.receipt_mailbox_may_confirm(&receipt, source)?
            {
                continue;
            }
            let (returns, _) = self.receipt_candidates::<F>(&receipt, source)?;
            if returns.len() < 2 || returns.iter().all(|one| one.draft_id() != Some(id)) {
                continue;
            }
            questions.push(ReceiptQuestion {
                receipt_id,
                received: crate::background_cron::display_received_at(
                    &receipt.received_date,
                    &receipt.received_time,
                ),
                returns: returns
                    .iter()
                    .filter_map(|one| {
                        Some(ReceiptQuestionReturn {
                            draft_id: one.draft_id()?,
                            party: one.sale().map(|sale| (sale.party, sale.party_name)),
                            amount: one.amount_payable(),
                            submitted_at: one.lifecycle().submitted_at.clone(),
                        })
                    })
                    .collect(),
            });
        }
        Ok(questions)
    }

    /// The filer's answer to a [`Self::receipt_questions`] question: the mail
    /// is for this return. A mail that no longer fits it confirms nothing.
    pub fn confirm_return_the_filer_named<F: QueueableForm>(
        &self,
        receipt_id: i64,
        draft_id: i64,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        let Some(receipt) = self.get_submission_receipt_by_id(receipt_id)? else {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        };
        let verdict = receipt.authentication.clone().unwrap_or_default();
        if crate::receipt_auth::receipt_is_authenticated(&verdict)
            != crate::receipt_auth::Authenticity::Verified
        {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        self.confirm_queueable_from_receipt_as::<F>(
            &receipt,
            ReceiptSource::BirEmail,
            Some(draft_id),
        )
    }

    /// A BIR email's receipt confirms the Submitted return it names, never a
    /// dry run (it reached nobody: the receipt is Ignored, as one with no
    /// return is).
    pub fn confirm_queueable_from_receipt<F: QueueableForm>(
        &self,
        receipt: &SubmissionReceipt,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        self.confirm_queueable_from_receipt_as::<F>(receipt, ReceiptSource::BirEmail, None)
    }

    pub(crate) fn confirm_queueable_from_receipt_as<F: QueueableForm>(
        &self,
        receipt: &SubmissionReceipt,
        source: ReceiptSource,
        expected_draft_id: Option<i64>,
    ) -> Result<ReceiptConfirmationOutcome, DbError> {
        let matches = |draft: &F| {
            matches!(draft.lifecycle().status, FilingStatus::Submitted)
                && source.may_confirm(draft.lifecycle().submitted_dry_run)
        };
        let by_period = match F::parse_period_code(&receipt.period) {
            Some((year, period)) => {
                let column = crate::forms::queueable::period_column(&period);
                if let Some(expected) = expected_draft_id {
                    self.conn
                        .query_row(
                            "SELECT data_json FROM form_drafts
                             WHERE id = ?1 AND tin = ?2 AND form_code = ?3 AND taxable_year = ?4 AND quarter = ?5",
                            params![expected, &receipt.tin, F::FORM_CODE, i64::from(year), column],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?
                        .map(|raw| {
                            let mut draft: F = serde_json::from_str(&raw)?;
                            draft.set_draft_id(Some(expected));
                            Ok::<_, DbError>(draft)
                        })
                        .transpose()?
                        .filter(|draft| matches(draft))
                } else {
                    self.get_queueable_draft::<F>(&receipt.tin, year, column)?
                        .filter(|draft| matches(draft))
                }
            }
            None => None,
        };
        // Event-based forms (1706, 1800, …) key drafts by the dashboard's
        // open-ended slot while the official filename carries a date (and a
        // TCT number), so the period alone can't find them. Match the exact
        // filename the worker uploaded instead.
        let by_name = by_period.is_none();
        let draft = match by_period {
            Some(draft) => Some(draft),
            None => self.queueable_by_receipt_name::<F>(receipt, source, expected_draft_id)?,
        };
        let Some(mut draft) = draft else {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        };
        if expected_draft_id.is_some_and(|expected| draft.draft_id() != Some(expected)) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        if !matches(&draft) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let receipt_id = receipt.id.ok_or_else(|| {
            DbError::Other(format!(
                "A {} receipt must be persisted before it can confirm a submission",
                F::FORM_CODE
            ))
        })?;
        if self.receipt_is_spent(receipt, source)?
            || !self.receipt_mailbox_may_confirm(receipt, source)?
        {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        let submitted_at = draft.lifecycle().submitted_at.clone().ok_or_else(|| {
            DbError::Other(format!(
                "Submitted {} draft has no submission timestamp",
                F::FORM_CODE
            ))
        })?;
        chrono::DateTime::parse_from_rfc3339(&submitted_at).map_err(|error| {
            DbError::Other(format!(
                "Submitted {} draft has an invalid submission timestamp: {error}",
                F::FORM_CODE
            ))
        })?;
        let receipt_dt = receipt_time(receipt)?;
        let authorized_at = draft
            .lifecycle()
            .queue_authorization
            .as_ref()
            .map(|auth| auth.authorized_at.clone());
        if !crate::filing_queue::receipt_belongs_to_this_generation(
            receipt_dt,
            authorized_at.as_deref(),
            &submitted_at,
        ) {
            return Ok(ReceiptConfirmationOutcome::Ignored);
        }
        draft.lifecycle_mut().transition_to_confirmed(
            format!("{}T{}", receipt.received_date, receipt.received_time),
            Some(receipt_id),
            Some(receipt.filename.clone()),
        );
        self.save_confirmed_queueable(&draft)?;
        if by_name {
            // Asked again at the next poll while another mail still fits two.
            self.resolve_alert(
                Some(&receipt.tin),
                super::alert_kinds::RECEIPT_FITS_TWO_RETURNS,
            )?;
        }
        Ok(ReceiptConfirmationOutcome::Confirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::queueable::test_support::TestForm;

    /// The shape the app writes (the send-time copy's fixture): the queueable lifecycle is
    /// #[serde(flatten)], so a stored submitted row carries submitted_at at the TOP level of
    /// its JSON — never nested under "lifecycle" — and the round-trip keeps it.
    #[test]
    fn the_stored_lifecycle_is_flat_and_round_trips() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut form = TestForm::new(6, 10.0);
        form.lifecycle.submitted_at = Some("2026-05-10T01:02:03+00:00".to_string());
        db.save_queueable_draft(&form).unwrap();
        let stored_json: String = db
            .conn
            .query_row(
                "SELECT data_json FROM form_drafts WHERE form_code = ?1",
                params![TestForm::CODE],
                |row| row.get(0),
            )
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&stored_json).unwrap();
        assert_eq!(
            value.get("submitted_at").and_then(|v| v.as_str()),
            Some("2026-05-10T01:02:03+00:00"),
            "flat at the top level"
        );
        assert!(value.get("lifecycle").is_none(), "never nested");
        let read_back = db
            .get_queueable_draft::<TestForm>(&form.tin, 2025, 6)
            .unwrap()
            .unwrap();
        assert_eq!(
            read_back.lifecycle.submitted_at.as_deref(),
            Some("2026-05-10T01:02:03+00:00")
        );
    }

    /// The completed send path, end to end through the database: the worker
    /// claims the queued row, the send finishes through
    /// `finish_claimed_queueable_submission`, and the stored row must carry
    /// the send time at the TOP level of its JSON — the one shape archive
    /// imports read. A hand-saved draft would pass even if that path stopped
    /// writing it; this drives the path itself.
    #[test]
    fn the_completed_send_writes_the_send_time_at_the_top_level() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let form = queued();
        store(&db, &form);
        let claimed = db
            .claim_queued_queueable::<TestForm>(
                TIN,
                2025,
                6,
                &form.lifecycle.queued_submission_fingerprint,
                &form.lifecycle.next_retry_at,
                form.lifecycle.submission_attempts,
            )
            .unwrap();
        let ClaimQueueableResult::Claimed { mut draft, token } = claimed else {
            panic!("the queued draft is claimed");
        };
        let filename = draft.submission_filename();
        draft.lifecycle.transition_to_submitted(filename, false);
        let sent_at = draft
            .lifecycle
            .submitted_at
            .clone()
            .expect("the transition stamps the send time");
        db.finish_claimed_queueable_submission(&draft, &token)
            .expect("the completed send is recorded");
        let stored_json: String = db
            .conn
            .query_row(
                "SELECT data_json FROM form_drafts WHERE id = ?1",
                params![draft.id.expect("the claimed row carries its id")],
                |row| row.get(0),
            )
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&stored_json).unwrap();
        assert_eq!(
            value.get("submitted_at").and_then(|v| v.as_str()),
            Some(sent_at.as_str()),
            "the completed send's time is flat at the top level, exactly as the transition stamped it: {stored_json}"
        );
        assert!(value.get("lifecycle").is_none(), "never nested");
        let read_back = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        assert!(read_back.lifecycle.submitted_at.is_some());
    }

    #[test]
    fn a_legacy_row_with_a_null_period_column_is_adopted_not_duplicated() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut form = TestForm::new(6, 10.0);
        let legacy = serde_json::to_string(&form).unwrap();
        db.conn
            .execute(
                "INSERT INTO form_drafts
                    (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES (?1, ?2, 2025, NULL, 'M06', 'Draft', ?3)",
                params![form.tin, TestForm::CODE, legacy],
            )
            .unwrap();
        form.amount = 11.0;
        db.save_queueable_draft(&form).unwrap();
        let rows: Vec<(Option<i64>, String)> = db
            .conn
            .prepare("SELECT quarter, data_json FROM form_drafts WHERE form_code = ?1")
            .unwrap()
            .query_map(params![TestForm::CODE], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, Some(6));
        let stored: TestForm = serde_json::from_str(&rows[0].1).unwrap();
        assert_eq!(stored.amount, 11.0);
        assert_eq!(
            db.get_queueable_draft::<TestForm>(&form.tin, 2025, 6)
                .unwrap()
                .map(|f| f.amount),
            Some(11.0)
        );
    }

    fn save_profile_with_inbox(db: &Database) {
        if db.get_profile("12345678800000").unwrap().is_none() {
            let profile: crate::profile::TaxpayerProfile = serde_json::from_value(serde_json::json!({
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
    }

    fn mark_receipt_mailbox(db: &Database, receipt: &SubmissionReceipt, mailbox: &str) {
        save_profile_with_inbox(db);
        db.persist_google_oauth_for_inbox(mailbox, "access-fixture", "refresh-fixture", None)
            .unwrap();
        db.save_receipt_mail_message(
            receipt.id.unwrap(),
            123,
            receipt.id.unwrap() as u32,
            mailbox,
        )
        .unwrap();
    }

    fn rows(db: &Database) -> Vec<(i64, i64, String)> {
        db.conn
            .prepare("SELECT id, quarter, status FROM form_drafts WHERE form_code = ?1 ORDER BY id")
            .unwrap()
            .query_map(params![TestForm::CODE], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn a_rekeyed_draft_moves_its_row() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let id = db.save_queueable_draft(&TestForm::new(6, 10.0)).unwrap();
        let mut loaded = db
            .get_queueable_draft::<TestForm>("123-456-788-00000", 2025, 6)
            .unwrap()
            .unwrap();
        assert_eq!(loaded.id, Some(id));
        loaded.month = 7;
        loaded.amount = 12.0;
        assert_eq!(db.save_queueable_draft(&loaded).unwrap(), id);
        assert_eq!(rows(&db), vec![(id, 7, "Draft".to_string())]);
        let moved = db
            .get_queueable_draft::<TestForm>("123-456-788-00000", 2025, 7)
            .unwrap()
            .unwrap();
        assert_eq!((moved.id, moved.amount), (Some(id), 12.0));
    }

    #[test]
    fn a_rekey_never_touches_a_non_draft_old_row() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let id = db.save_queueable_draft(&TestForm::new(6, 10.0)).unwrap();
        db.conn
            .execute(
                "UPDATE form_drafts SET status = 'Filed' WHERE id = ?1",
                params![id],
            )
            .unwrap();
        let mut copy = TestForm::new(7, 12.0);
        copy.id = Some(id);
        let new_id = db.save_queueable_draft(&copy).unwrap();
        assert_ne!(new_id, id);
        assert_eq!(
            rows(&db),
            vec![
                (id, 6, "Filed".to_string()),
                (new_id, 7, "Draft".to_string())
            ]
        );
    }

    #[test]
    fn a_rekey_onto_another_draft_is_refused() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let first = db.save_queueable_draft(&TestForm::new(6, 10.0)).unwrap();
        let second = db.save_queueable_draft(&TestForm::new(7, 20.0)).unwrap();
        let mut loaded = db
            .get_queueable_draft::<TestForm>("123-456-788-00000", 2025, 6)
            .unwrap()
            .unwrap();
        loaded.month = 7;
        let error = db.save_queueable_draft(&loaded).unwrap_err();
        assert!(error.to_string().contains(REKEY_COLLISION_MESSAGE));
        assert_eq!(
            rows(&db),
            vec![
                (first, 6, "Draft".to_string()),
                (second, 7, "Draft".to_string())
            ]
        );
        let kept = db
            .get_queueable_draft::<TestForm>("123-456-788-00000", 2025, 7)
            .unwrap()
            .unwrap();
        assert_eq!(kept.amount, 20.0);
    }

    const TIN: &str = "123-456-788-00000";

    /// Store `form` directly with its own status, as the worker would.
    fn store(db: &Database, form: &TestForm) -> i64 {
        let id = db
            .save_queueable_draft(&TestForm::new(form.month, 0.0))
            .unwrap();
        let mut stamped = form.clone();
        stamped.id = Some(id);
        db.conn
            .execute(
                "UPDATE form_drafts SET status = ?1, data_json = ?2 WHERE id = ?3",
                params![
                    filing_status_to_db(&form.lifecycle.status),
                    serde_json::to_string(&stamped).unwrap(),
                    id
                ],
            )
            .unwrap();
        id
    }

    fn queued() -> TestForm {
        let mut form = TestForm::new(6, 10.0);
        form.queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        form
    }

    fn submitted() -> TestForm {
        let mut form = queued();
        let filename = form.submission_filename();
        form.lifecycle.transition_to_submitted(filename, false);
        form
    }

    fn confirmed() -> TestForm {
        let mut form = submitted();
        form.lifecycle
            .transition_to_confirmed("2025-07-01T08:00:00".to_string(), Some(42), None);
        form
    }

    fn snapshots(db: &Database) -> Vec<crate::db::AmendmentSnapshot> {
        db.list_amendment_snapshots(TestForm::CODE, TIN, 2025, "M06")
            .unwrap()
    }

    #[test]
    fn reverting_a_queued_return_is_a_plain_revert() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let id = store(&db, &queued());
        let result = db
            .revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();
        assert_eq!(result.previous_status, FilingStatus::Queued);
        assert_eq!(result.snapshot_id, None);
        assert!(!result.marked_amended);
        assert!(!result.draft.is_amended);
        assert_eq!(rows(&db), vec![(id, 6, "Draft".to_string())]);
        let stored = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        assert!(stored.lifecycle.is_editable());
        assert!(stored.lifecycle.submitted_payload.is_none());
        assert!(snapshots(&db).is_empty());
    }

    #[test]
    fn reverting_a_submitted_return_snapshots_it_and_marks_an_amendment() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let form = submitted();
        let id = store(&db, &form);
        let result = db
            .revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();
        assert_eq!(result.previous_status, FilingStatus::Submitted);
        assert!(result.marked_amended);
        assert_eq!(rows(&db), vec![(id, 6, "Draft".to_string())]);
        let stored = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        assert!(stored.is_amended);
        assert!(stored.lifecycle.is_editable());
        assert_eq!(stored.id, Some(id));

        let kept = snapshots(&db);
        assert_eq!(kept.len(), 1);
        assert_eq!(Some(kept[0].id), result.snapshot_id);
        assert_eq!(kept[0].status_at_revert, "Submitted");
        assert_eq!(kept[0].submitted_at, form.lifecycle.submitted_at);
        assert_eq!(kept[0].confirmed_at, None);
        assert_eq!(
            kept[0].submission_filename,
            form.lifecycle.submission_filename
        );
        assert_eq!(kept[0].payload_source, SnapshotPayloadSource::Stored);
        assert_eq!(kept[0].submitted_xml, form.lifecycle.submitted_payload);
        assert_eq!(kept[0].period_key, "M06");
    }

    fn dry_run() -> TestForm {
        let mut form = queued();
        let filename = form.submission_filename();
        form.lifecycle.transition_to_submitted(filename, true);
        form
    }

    fn relay_sent() -> TestForm {
        let mut form = submitted();
        form.lifecycle.relay_receipt = Some("a.b.c".to_string());
        form
    }

    fn paid() -> TestForm {
        let mut form = confirmed();
        form.lifecycle.status = FilingStatus::Paid;
        form
    }

    /// A dry run reached nobody: Revert to Draft gives back a plain Draft, as a
    /// cancelled queue does (no snapshot, no amended mark, no sent payload).
    #[test]
    fn reverting_a_dry_run_is_a_plain_revert_and_leaves_no_original() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let id = store(&db, &dry_run());
        let result = db
            .revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();
        assert_eq!(result.previous_status, FilingStatus::Submitted);
        assert_eq!(result.snapshot_id, None);
        assert!(!result.marked_amended);
        assert!(!result.draft.is_amended);
        assert!(!result.draft.lifecycle.submitted_dry_run);
        assert_eq!(rows(&db), vec![(id, 6, "Draft".to_string())]);
        let stored = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        assert!(stored.lifecycle.is_editable());
        assert!(!stored.is_amended);
        assert!(!stored.lifecycle.submitted_dry_run);
        assert!(stored.lifecycle.submitted_payload.is_none());
        assert!(stored.lifecycle.submitted_at.is_none());
        assert!(snapshots(&db).is_empty());
        // Sent again, it is the original.
        assert!(
            !db.has_filed_original(TIN, TestForm::CODE, 2025, "M06", None)
                .unwrap()
        );
    }

    /// An amendment's first save over a dry run is refused: there is no filed
    /// return to amend, and the dry run stays as it was.
    #[test]
    fn an_amendment_saved_over_a_dry_run_is_refused() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let sent = dry_run();
        let id = store(&db, &sent);
        let mut amended = sent.clone();
        amended.lifecycle.revert_to_draft();
        amended.is_amended = true;
        amended.id = Some(id);
        let base = AmendmentBase {
            status: FilingStatus::Submitted,
            updated_at: sent.lifecycle.updated_at.clone(),
        };
        let error = db
            .save_queueable_amendment(&amended, &base)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Test send: not filed. Nothing reached the BIR."),
            "{error}"
        );
        assert_eq!(rows(&db), vec![(id, 6, "Submitted".to_string())]);
        assert!(snapshots(&db).is_empty());
    }

    /// A real send, one through the relay with a receipt, and a Confirmed one
    /// still go back as an amendment with their snapshot; Paid never reverts.
    #[test]
    fn reverting_a_real_or_relay_send_or_a_confirmed_return_still_amends() {
        for form in [submitted(), relay_sent(), confirmed()] {
            let db = Database::open_in_memory_for_tests().unwrap();
            store(&db, &form);
            let result = db
                .revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
                .unwrap();
            assert!(result.marked_amended, "{:?}", form.lifecycle.status);
            assert!(result.snapshot_id.is_some());
            assert_eq!(snapshots(&db).len(), 1);
        }
        let db = Database::open_in_memory_for_tests().unwrap();
        store(&db, &paid());
        assert!(
            db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
                .is_err()
        );
    }

    /// Matched by the uploaded filename (an event-based form's period does
    /// not key it), a BIR email skips a dry run that shares the filename and
    /// confirms the real send; with only the dry run, it is Ignored.
    #[test]
    fn a_bir_email_by_filename_skips_a_dry_run_and_confirms_the_real_send() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let dry = dry_run();
        let filename = dry.lifecycle.submission_filename.clone().unwrap();
        let dry_id = store(&db, &dry);
        let local_now =
            chrono::Utc::now() + chrono::Duration::hours(8) + chrono::Duration::minutes(1);
        let confirmation = crate::receipt::BirReceiptConfirmation {
            filename: format!("{}.xml", filename.split('#').next().unwrap()),
            date_received: local_now.date_naive(),
            time_received: local_now.time(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let (mut receipt, _) = db.save_submission_receipt(&confirmation).unwrap();
        receipt.period = "03152025_T123456".to_string();
        mark_receipt_mailbox(&db, &receipt, "sample@example.com");
        assert_eq!(
            db.confirm_queueable_from_receipt::<TestForm>(&receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
        // A real send of another period under the same uploaded filename.
        let mut real = submitted();
        real.month = 7;
        real.lifecycle.submission_filename = Some(filename.clone());
        let real_id = store(&db, &real);
        assert_eq!(
            db.confirm_queueable_from_receipt::<TestForm>(&receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let status = |id: i64| -> String {
            db.conn
                .query_row(
                    "SELECT status FROM form_drafts WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .unwrap()
        };
        assert_eq!(status(dry_id), "Submitted");
        assert_eq!(status(real_id), "Confirmed");
    }

    /// A receipt carried by another mailbox never confirms this profile's queueable return.
    #[test]
    fn a_queueable_receipt_confirms_only_the_mailbox_that_received_it() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let real = submitted();
        let filename = real.lifecycle.submission_filename.clone().unwrap();
        let id = store(&db, &real);
        let local_now =
            chrono::Utc::now() + chrono::Duration::hours(8) + chrono::Duration::minutes(1);
        let confirmation = crate::receipt::BirReceiptConfirmation {
            filename: format!("{}.xml", filename.split('#').next().unwrap()),
            date_received: local_now.date_naive(),
            time_received: local_now.time(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "This confirms receipt".to_string(),
            raw_html: None,
        };
        let (mut receipt, _) = db.save_submission_receipt(&confirmation).unwrap();
        receipt.period = "03152025_T123456".to_string();
        mark_receipt_mailbox(&db, &receipt, "other@example.com");
        assert_eq!(
            db.confirm_queueable_from_receipt::<TestForm>(&receipt)
                .unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
        let stored = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        assert_eq!(stored.id, Some(id));
        assert_eq!(stored.lifecycle.status, FilingStatus::Submitted);
    }

    /// save-009's original: a dry run is none; a real send, a relay send,
    /// Confirmed and Paid are.
    #[test]
    fn a_dry_run_is_not_a_filed_original() {
        let db = Database::open_in_memory_for_tests().unwrap();
        store(&db, &dry_run());
        assert!(
            !db.has_filed_original(TIN, TestForm::CODE, 2025, "M06", None)
                .unwrap()
        );
        // Flag under `lifecycle` (another build's shape) reads the same.
        db.conn
            .execute(
                "UPDATE form_drafts SET data_json = json_set(json_remove(data_json, '$.submitted_dry_run'), '$.lifecycle', json('{\"submitted_dry_run\":true}'))",
                [],
            )
            .unwrap();
        assert!(
            !db.has_filed_original(TIN, TestForm::CODE, 2025, "M06", None)
                .unwrap()
        );
        for form in [submitted(), relay_sent(), confirmed(), paid()] {
            let db = Database::open_in_memory_for_tests().unwrap();
            store(&db, &form);
            assert!(
                db.has_filed_original(TIN, TestForm::CODE, 2025, "M06", None)
                    .unwrap(),
                "{:?}",
                form.lifecycle.status
            );
        }
    }

    #[test]
    fn reverting_a_confirmed_return_keeps_its_receipt_and_every_earlier_snapshot() {
        let db = Database::open_in_memory_for_tests().unwrap();
        store(&db, &confirmed());
        db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();

        // File the amendment, then revert it again: both snapshots remain.
        let mut amended = db
            .get_queueable_draft::<TestForm>(TIN, 2025, 6)
            .unwrap()
            .unwrap();
        amended.amount = 12.0;
        amended
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        let filename = amended.submission_filename();
        amended.lifecycle.transition_to_submitted(filename, false);
        let json = serde_json::to_string(&amended).unwrap();
        db.conn
            .execute(
                "UPDATE form_drafts SET status = 'Submitted', data_json = ?1",
                params![json],
            )
            .unwrap();
        db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();

        let kept = snapshots(&db);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].status_at_revert, "Confirmed");
        assert_eq!(kept[0].receipt_id, Some(42));
        assert_eq!(kept[0].confirmed_at.as_deref(), Some("2025-07-01T08:00:00"));
        assert!(
            kept[0]
                .submitted_xml
                .as_deref()
                .unwrap()
                .contains("txtTax14=10.00")
        );
        assert!(
            kept[1]
                .submitted_xml
                .as_deref()
                .unwrap()
                .contains("txtTax14=12.00")
        );
        assert_eq!(rows(&db).len(), 1);
    }

    #[test]
    fn a_2200a_snapshot_rebuild_uses_the_dynamic_others_layout() {
        let profile: crate::profile::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "id": null, "full_name": "Sample Distillery Corp", "tin": {"segment1": "123",
            "segment2": "456", "segment3": "788", "branch": "00000"}, "rdo_code": "039",
            "line_of_business": "Distilling", "registered_address": "123 Sample St Quezon City",
            "zip_code": "1100", "phone": "0281234567", "email": "sample.taxpayer@example.com",
            "default_form_type": "2200A", "taxpayer_type": "Corporation"
        }))
        .unwrap();
        let mut draft =
            crate::forms::form_2200a::Form2200ADraft::new_from_profile(&profile, 2025, 3);
        for index in 0..4 {
            let row = draft.other_mut(index).expect("Others row");
            row.atc_digits = format!("99{index}");
            row.description = format!("Added product {index}");
            row.bracket = "Per liter".to_string();
            row.rate = "10".to_string();
        }
        draft.lifecycle.submitted_payload = None;

        let (xml, source) = sent_payload(&draft);
        assert_eq!(source, SnapshotPayloadSource::Regenerated);
        assert!(
            xml.as_deref()
                .expect("the dynamic layout rebuilds")
                .contains("frm2200Av2020:txtSched1_xa_others4_Atc")
        );
    }

    #[test]
    fn an_older_return_without_stored_plaintext_gets_a_regenerated_copy() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut form = confirmed();
        form.lifecycle.submitted_payload = None;
        store(&db, &form);
        db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap();
        let kept = snapshots(&db);
        assert_eq!(kept[0].payload_source, SnapshotPayloadSource::Regenerated);
        assert_eq!(
            kept[0].submitted_xml.as_deref(),
            Some(form.official_payload().unwrap().as_str())
        );
    }

    #[test]
    fn a_paid_or_draft_return_is_refused_and_nothing_changes() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut paid = confirmed();
        paid.lifecycle.status = FilingStatus::Paid;
        let id = store(&db, &paid);
        let error = db
            .revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
            .unwrap_err();
        assert!(error.to_string().contains("Paid"), "{error}");
        assert_eq!(rows(&db), vec![(id, 6, "Paid".to_string())]);
        assert!(snapshots(&db).is_empty());

        db.save_queueable_draft(&TestForm::new(7, 1.0)).unwrap();
        assert!(
            db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 7)
                .is_err()
        );
    }

    #[test]
    fn a_failed_save_rolls_back_the_snapshot() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let id = store(&db, &submitted());
        db.conn
            .execute_batch(
                "CREATE TRIGGER block_revert BEFORE UPDATE ON form_drafts
                 BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
            )
            .unwrap();
        assert!(
            db.revert_queueable_for_amendment::<TestForm>(TIN, 2025, 6)
                .is_err()
        );
        assert!(snapshots(&db).is_empty());
        assert_eq!(rows(&db), vec![(id, 6, "Submitted".to_string())]);
    }

    /// The sale's boxes, as each form holds them.
    struct SaleBoxes<F> {
        entry: fn(&mut F, u32),
        title: fn(&mut F, &str),
        day: fn(&mut F, u8),
        party: fn(&mut F, &str, &str),
        declaration: fn(&mut F, &str),
        filing_year: fn(&mut F, u16),
        amended: fn(&mut F, bool),
    }

    fn with_status<F: QueueableForm>(db: &Database, draft: &F, status: FilingStatus) {
        let mut stored = draft.clone();
        stored.lifecycle_mut().status = status.clone();
        db.conn
            .execute(
                "UPDATE form_drafts SET status = ?1, data_json = ?2 WHERE id = ?3",
                params![
                    filing_status_to_db(&status),
                    serde_json::to_string(&stored).unwrap(),
                    draft.draft_id()
                ],
            )
            .unwrap();
    }

    /// One day and one title number: refused only when the two are surely one
    /// sale, asked when they may not be, and never compared for the return's
    /// own row or an amended return.
    fn one_sale_or_two<F: QueueableForm>(sample: F, boxes: SaleBoxes<F>) {
        let db = Database::open_in_memory_for_tests().unwrap();
        let certain = |draft: &F| db.same_sale(draft).unwrap().map(|same| same.certain);
        let mut first = sample;
        first.set_draft_id(None);
        (boxes.entry)(&mut first, 1);
        (boxes.title)(&mut first, "T-12345");
        assert_eq!(certain(&first), None, "the only one");
        let id = db.save_queueable_draft(&first).unwrap();
        first.set_draft_id(Some(id));

        let mut second = first.clone();
        second.set_draft_id(None);
        (boxes.entry)(&mut second, 2);
        for same in ["T-12345", "t12345", " T-123-45 ", "t 123 45"] {
            (boxes.title)(&mut second, same);
            assert_eq!(certain(&second), Some(true), "{same}");
        }
        let told = db.same_sale(&second).unwrap().unwrap();
        assert_eq!(told.field, "tct_number");
        assert!(
            told.message.contains("title number t 123 45"),
            "{}",
            told.message
        );

        // Another sale: its own day or title number.
        let mut other = second.clone();
        (boxes.day)(&mut other, 28);
        assert_eq!(certain(&other), None, "another day");
        for own in ["T-99999", ""] {
            let mut other = second.clone();
            (boxes.title)(&mut other, own);
            assert_eq!(certain(&other), None, "title {own:?}");
        }

        // One title sold to, or by, two people: the filer answers.
        for (tin, name) in [
            ("222-333-444-00000", "Another Person"),
            ("222-333-444-00000", ""),
            ("000-000-000-00000", "Another Person"),
            ("", ""),
        ] {
            let mut other = second.clone();
            (boxes.party)(&mut other, tin, name);
            let asked = db.same_sale(&other).unwrap().unwrap();
            assert!(!asked.certain, "{tin:?} {name:?}");
            let shown = if name.is_empty() { "blank" } else { name };
            assert!(
                asked.message.contains(&format!(": {shown} here, ")),
                "{}",
                asked.message
            );
        }

        // Two parcels of one title: the question names what differs.
        let mut parcel = first.clone();
        (boxes.declaration)(&mut parcel, "D-001-00123");
        with_status(&db, &parcel, FilingStatus::Draft);
        let mut other = second.clone();
        for (number, expected) in [("D-001-00456", false), ("d 001 00123", true), ("", true)] {
            (boxes.declaration)(&mut other, number);
            assert_eq!(certain(&other), Some(expected), "declaration {number:?}");
        }
        (boxes.declaration)(&mut other, "D-001-00456");
        let asked = db.same_sale(&other).unwrap().unwrap().message;
        let differs = "Tax declaration number: D-001-00456 here, D-001-00123 there.";
        assert!(asked.contains(differs), "{asked}");

        // Land without a title is never refused, whatever the box says.
        (boxes.title)(&mut parcel, "NA");
        with_status(&db, &parcel, FilingStatus::Draft);
        for none in ["NA", "n/a", "None", "--", "NOT APPLICABLE"] {
            (boxes.title)(&mut other, none);
            for number in ["D-001-00456", "D-001-00123", ""] {
                (boxes.declaration)(&mut other, number);
                let asked = db.same_sale(&other).unwrap().expect(none);
                assert!(!asked.certain, "{none} {number:?}");
                assert!(
                    asked.message.contains("no title number either"),
                    "{}",
                    asked.message
                );
            }
        }
        (boxes.title)(&mut other, "T-12345");
        assert_eq!(certain(&other), None, "beside untitled land");
        with_status(&db, &first, FilingStatus::Draft);

        // A December sale can be filed under either year, in the same entry.
        let mut next_year = second.clone();
        (boxes.filing_year)(&mut next_year, first.taxable_year() + 1);
        for entry in [1, 2] {
            (boxes.entry)(&mut next_year, entry);
            let told = db.same_sale(&next_year).unwrap().expect("another year");
            assert!(told.certain, "entry {entry}");
            let year = format!("in the returns of {}", first.taxable_year());
            assert!(told.message.contains(&year), "{}", told.message);
        }

        // An amended return has the original's day and title number.
        let mut amended = second.clone();
        (boxes.amended)(&mut amended, true);
        assert_eq!(certain(&amended), None, "an amended return of its own");
        let mut stored_amended = first.clone();
        (boxes.amended)(&mut stored_amended, true);
        with_status(&db, &stored_amended, FilingStatus::Draft);
        assert_eq!(certain(&second), None, "beside an amended one");

        // Sent, and BIR may have refused it: the filer answers.
        for (status, expected) in [
            (FilingStatus::Draft, true),
            (FilingStatus::Queued, true),
            (FilingStatus::Submitted, false),
            (FilingStatus::Confirmed, true),
            (FilingStatus::Paid, true),
        ] {
            with_status(&db, &first, status.clone());
            assert_eq!(certain(&second), Some(expected), "{status:?}");
            assert_eq!(certain(&first), None, "its own row, {status:?}");
        }
        with_status(&db, &first, FilingStatus::Draft);

        // A Draft is saved as typed; the queue takes only one of the two.
        let second_id = db.save_queueable_draft(&second).unwrap();
        second.set_draft_id(Some(second_id));
        second.lifecycle_mut().status = FilingStatus::Queued;
        let refused = db.save_queued_queueable(&second).unwrap_err().to_string();
        assert!(refused.contains("has title number"), "{refused}");
    }

    /// BIR's mail for `draft`'s file, received `minutes` from now. `message`:
    /// its message id.
    fn mail<F: QueueableForm>(
        db: &Database,
        draft: &F,
        minutes: i64,
        message: &str,
    ) -> SubmissionReceipt {
        let received =
            chrono::Utc::now() + chrono::Duration::hours(8) + chrono::Duration::minutes(minutes);
        let confirmation = crate::receipt::BirReceiptConfirmation {
            filename: format!(
                "{}.xml",
                draft.submission_filename().split('#').next().unwrap()
            ),
            date_received: received.date_naive(),
            time_received: received.time(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: format!("This confirms receipt {message}"),
            raw_html: None,
        };
        let (receipt, _) = db
            .save_submission_receipt_with_email_date_and_authentication(
                &confirmation,
                None,
                Some(&crate::receipt_auth::verified_bir_authentication_for_tests()),
            )
            .unwrap();
        let mailbox = "sample@example.com";
        let id = receipt.id.unwrap();
        save_profile_with_inbox(db);
        db.persist_google_oauth_for_inbox(mailbox, "access-fixture", "refresh-fixture", None)
            .unwrap();
        db.save_receipt_mail_message_with_id(id, 123, id as u32, mailbox, Some(message))
            .unwrap();
        receipt
    }

    /// Two Submitted returns of one file name, sent `minutes` ago.
    fn two_of_one_name<F: QueueableForm>(
        db: &Database,
        sample: &F,
        entry: fn(&mut F, u32),
        minutes: [i64; 2],
    ) -> [F; 2] {
        let mut number = 0;
        minutes.map(|minutes| {
            number += 1;
            let mut draft = sample.clone();
            draft.set_draft_id(None);
            entry(&mut draft, number);
            let id = db.save_queueable_draft(&draft).unwrap();
            draft.set_draft_id(Some(id));
            draft
                .queue(crate::filing_queue::QueueAuthSource::Gui)
                .unwrap();
            let name = draft.submission_filename();
            draft.lifecycle_mut().transition_to_submitted(name, false);
            // As if queued before it was sent, too.
            draft.lifecycle_mut().queue_authorization = None;
            let sent = chrono::Utc::now() - chrono::Duration::minutes(minutes);
            draft.lifecycle_mut().submitted_at = Some(sent.to_rfc3339());
            with_status(db, &draft, FilingStatus::Submitted);
            draft
        })
    }

    /// One BIR mail confirms at most one return, and the app never guesses
    /// which one.
    fn one_mail_confirms_one<F: QueueableForm>(sample: F, entry: fn(&mut F, u32)) {
        use ReceiptConfirmationOutcome::{Confirmed, Ignored};
        let statuses = |db: &Database| -> Vec<String> {
            let mut stmt = db
                .conn
                .prepare("SELECT json_extract(data_json, '$.status') FROM form_drafts ORDER BY id")
                .unwrap();
            let rows = stmt.query_map([], |row| row.get(0)).unwrap();
            rows.collect::<Result<_, _>>().unwrap()
        };
        let asked = |db: &Database| {
            db.list_active_alerts(None)
                .unwrap()
                .iter()
                .filter(|alert| alert.kind == crate::db::alert_kinds::RECEIPT_FITS_TWO_RETURNS)
                .count()
        };

        // Only the first was sent when BIR answered: no doubt whose mail it
        // is. Offered again at every poll, it never confirms the second.
        let db = Database::open_in_memory_for_tests().unwrap();
        let [first, second] = two_of_one_name(&db, &sample, entry, [90, 5]);
        let answer = mail(&db, &first, -60, "<a@bir>");
        let offer = |receipt| db.confirm_submission_from_receipt(receipt).unwrap();
        assert_eq!(offer(&answer), Confirmed);
        assert_eq!(statuses(&db), ["Confirmed", "Submitted"]);
        with_status(
            &db,
            &{
                let mut early = second.clone();
                early.lifecycle_mut().submitted_at = first.lifecycle().submitted_at.clone();
                early
            },
            FilingStatus::Submitted,
        );
        for _ in 0..2 {
            assert_eq!(offer(&answer), Ignored);
            assert_eq!(statuses(&db), ["Confirmed", "Submitted"]);
        }
        // The same mail read from another mailbox: its text differs, its
        // message id does not.
        let copy = mail(&db, &first, -59, "<a@bir>");
        assert_ne!(copy.id, answer.id);
        assert_eq!(offer(&copy), Ignored);
        // A copy whose message id was not kept: its file and BIR's time.
        for form in ["", "+08:00"] {
            db.conn
                .execute(
                    "UPDATE form_drafts SET data_json = json_set(data_json,
                         '$.confirmed_at', ?1) WHERE status = 'Confirmed'",
                    params![format!(
                        "{}T{}{form}",
                        copy.received_date, copy.received_time
                    )],
                )
                .unwrap();
            db.conn
                .execute(
                    "UPDATE receipt_mail_messages SET message_id = NULL WHERE receipt_id = ?1",
                    params![copy.id],
                )
                .unwrap();
            assert_eq!(offer(&copy), Ignored, "{form}");
        }
        assert_eq!(asked(&db), 0);
        // BIR's answer to the second.
        assert_eq!(offer(&mail(&db, &second, 1, "<b@bir>")), Confirmed);
        assert_eq!(statuses(&db), ["Confirmed", "Confirmed"]);

        // An imported return keeps the receipt number of another computer. Here
        // that is the next mail's, which confirms its own return all the same.
        let imported = |db: &Database, draft: &F, receipt: i64, file: String, at: &str| {
            let mut stored = draft.clone();
            let life = stored.lifecycle_mut();
            life.receipt_id = Some(receipt);
            life.confirmed_at = Some(at.to_string());
            life.submission_filename = Some(file);
            with_status(db, &stored, FilingStatus::Confirmed);
        };
        for file in [first.submission_filename(), "another-file.xml".into()] {
            let db = Database::open_in_memory_for_tests().unwrap();
            let [first, second] = two_of_one_name(&db, &sample, entry, [90, 5]);
            imported(&db, &first, 1, file, "2026-01-05T08:00:00");
            let answer = mail(&db, &second, 1, "<e@bir>");
            assert_eq!(answer.id, Some(1));
            let offer = db.confirm_submission_from_receipt(&answer).unwrap();
            assert_eq!(offer, Confirmed);
            assert_eq!(statuses(&db), ["Confirmed", "Confirmed"]);
        }
        // Its own mail, read again here, stays its own.
        let db = Database::open_in_memory_for_tests().unwrap();
        let [first, _second] = two_of_one_name(&db, &sample, entry, [90, 80]);
        let foreign = mail(&db, &first, -70, "<f@bir>");
        db.conn
            .execute(
                "UPDATE submission_receipts SET filename = 'another-file.xml' WHERE id = ?1",
                params![foreign.id],
            )
            .unwrap();
        let own = mail(&db, &first, -60, "<g@bir>");
        let at = format!("{}T{}", own.received_date, own.received_time);
        let file = first.submission_filename();
        imported(&db, &first, foreign.id.unwrap(), file, &at);
        let offer = db.confirm_submission_from_receipt(&own).unwrap();
        assert_eq!(offer, Ignored);
        assert_eq!(statuses(&db), ["Confirmed", "Submitted"]);

        // Both were waiting when the mail came, an hour apart or not: the
        // filer says which one it is for, and it is spent after that.
        let db = Database::open_in_memory_for_tests().unwrap();
        let [first, second] = two_of_one_name(&db, &sample, entry, [70, 10]);
        let answer = mail(&db, &first, 1, "<c@bir>");
        let offer = |receipt| db.confirm_submission_from_receipt(receipt).unwrap();
        assert_eq!(offer(&answer), Ignored);
        assert_eq!(statuses(&db), ["Submitted", "Submitted"]);
        assert_eq!(asked(&db), 1);
        for draft in [&first, &second] {
            let questions = db.receipt_questions(draft).unwrap();
            assert_eq!(questions.len(), 1);
            assert_eq!(Some(questions[0].receipt_id), answer.id);
            let ids: Vec<_> = questions[0]
                .returns
                .iter()
                .map(|one| one.draft_id)
                .collect();
            assert_eq!(ids, [first.draft_id().unwrap(), second.draft_id().unwrap()]);
        }
        let name = |draft: &F| {
            db.confirm_return_the_filer_named::<F>(answer.id.unwrap(), draft.draft_id().unwrap())
                .unwrap()
        };
        assert_eq!(name(&second), Confirmed);
        assert_eq!(statuses(&db), ["Submitted", "Confirmed"]);
        assert_eq!(name(&first), Ignored, "spent");
        assert_eq!(offer(&answer), Ignored, "spent");
        assert!(db.receipt_questions(&first).unwrap().is_empty());
        assert_eq!(asked(&db), 0);

        // An amended return leaves its row; its history keeps the mail spent.
        db.revert_queueable_for_amendment::<F>(
            second.tin(),
            second.taxable_year(),
            second.period_column(),
        )
        .unwrap();
        assert_eq!(statuses(&db), ["Submitted", "Draft"]);
        assert_eq!(offer(&answer), Ignored);
        assert_eq!(statuses(&db), ["Submitted", "Draft"]);

        // An upload whose outcome is not known may be the mail's owner.
        let db = Database::open_in_memory_for_tests().unwrap();
        let [first, mut second] = two_of_one_name(&db, &sample, entry, [70, 10]);
        let life = second.lifecycle_mut();
        life.submission_put_started_at = life.submitted_at.take();
        with_status(&db, &second, FilingStatus::Queued);
        let answer = mail(&db, &first, 1, "<d@bir>");
        let offer = |receipt| db.confirm_submission_from_receipt(receipt).unwrap();
        assert_eq!(offer(&answer), Ignored);
        assert_eq!(statuses(&db), ["Submitted", "Queued"]);
    }

    #[test]
    fn one_bir_mail_confirms_one_1606_and_one_1706() {
        use crate::forms::{form_1606, form_1706};
        one_mail_confirms_one::<form_1706::Form1706Draft>(
            form_1706::tests::sample(),
            |draft, entry| draft.open_ended_key = entry,
        );
        one_mail_confirms_one::<form_1606::Form1606Draft>(
            form_1606::tests::sample(),
            |draft, entry| draft.open_ended_key = entry,
        );
    }

    /// A return keeps its row when its send fails and is queued again, and
    /// when it is amended in the app: the queue takes it each time.
    fn a_sale_is_sent_again<F: QueueableForm>(mut sale: F) {
        use crate::filing_queue::QueueAuthSource::Gui;
        let db = Database::open_in_memory_for_tests().unwrap();
        sale.set_draft_id(None);
        let id = db.save_queueable_draft(&sale).unwrap();
        sale.set_draft_id(Some(id));
        for turn in ["first", "again after a failed send"] {
            sale.queue(Gui).unwrap();
            assert_eq!(db.save_queued_queueable(&sale).unwrap(), id, "{turn}");
            sale = db.cancel_queued_queueable(&sale).unwrap();
        }
        sale.queue(Gui).unwrap();
        db.save_queued_queueable(&sale).unwrap();
        let mut sent = sale.clone();
        let filename = sent.submission_filename();
        sent.lifecycle_mut()
            .transition_to_submitted(filename, false);
        with_status(&db, &sent, FilingStatus::Submitted);
        let mut amended = db
            .revert_queueable_for_amendment::<F>(
                sent.tin(),
                sent.taxable_year(),
                sent.period_column(),
            )
            .unwrap();
        assert!(amended.marked_amended);
        amended.draft.queue(Gui).unwrap();
        assert_eq!(db.save_queued_queueable(&amended.draft).unwrap(), id);
    }

    #[test]
    fn a_1706_sale_is_known_by_its_day_title_and_buyer() {
        use crate::forms::form_1706::{Form1706Draft, tests::sample};
        one_sale_or_two::<Form1706Draft>(
            sample(),
            SaleBoxes {
                entry: |draft, entry| draft.open_ended_key = entry,
                title: |draft, title| draft.tct_number = title.into(),
                day: |draft, day| draft.transaction_day = day,
                party: |draft, tin, name| {
                    draft.buyer_tin = tin.into();
                    draft.buyer_branch_code = String::new();
                    draft.buyer_name = name.into();
                },
                declaration: |draft, number| draft.tax_declaration_number = number.into(),
                filing_year: |draft, year| draft.filing_year = year,
                amended: |draft, amended| draft.is_amended = amended,
            },
        );
        a_sale_is_sent_again(sample());
    }

    #[test]
    fn a_1606_sale_is_known_by_its_day_title_and_seller() {
        use crate::forms::form_1606::{Form1606Draft, tests::sample};
        one_sale_or_two::<Form1606Draft>(
            sample(),
            SaleBoxes {
                entry: |draft, entry| draft.open_ended_key = entry,
                title: |draft, title| draft.tct_number = title.into(),
                day: |draft, day| draft.transaction_day = day,
                party: |draft, tin, name| {
                    draft.seller_tin = tin.into();
                    draft.seller_name = name.into();
                },
                declaration: |draft, number| draft.tax_declaration_number = number.into(),
                filing_year: |draft, year| draft.filing_year = year,
                amended: |draft, amended| draft.is_amended = amended,
            },
        );
        a_sale_is_sent_again(sample());
    }

    /// The other forms' names are their period's: nothing to compare.
    #[test]
    fn other_forms_have_no_same_sale() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.save_queueable_draft(&TestForm::new(6, 1.0)).unwrap();
        assert!(db.same_sale(&TestForm::new(7, 1.0)).unwrap().is_none());
    }
}
