//! Runtime fixtures the recipe host may use only in the test environment.
//!
//! These functions are compiled into the development host because agent recipes run there, but
//! every one refuses to act unless `EBIR_TEST_ENV=1`. They use the same queue claim and
//! compare-and-swap finish paths as the submission worker; they never perform network I/O.

use crate::db::{Claim2551QSubmissionResult, Database, DbError};
use crate::forms::FilingStatus;
use crate::forms::form_2551q::Form2551QDraft;

/// Stage one already-sent, non-dry-run feed-path 2551Q for a feed recipe. The caller first queues a
/// valid return through the ordinary draft path. This fixture claims that exact queue generation,
/// marks the network PUT started, finishes it through the worker's compare-and-swap path, and
/// stores the relay evidence the worker would have stored after a verified send.
#[allow(clippy::too_many_arguments)]
pub fn stage_submitted_2551q_for_test(
    db: &Database,
    tin: &str,
    taxable_year: u16,
    quarter: u8,
    filename: String,
    relay_receipt: String,
    relay_ticket_jti: String,
) -> Result<Form2551QDraft, DbError> {
    if !crate::db::test_environment() {
        return Err(DbError::Other(
            "test fixtures exist only in the test environment".to_owned(),
        ));
    }
    let queued = db
        .get_2551q_draft(tin, taxable_year, quarter)?
        .ok_or_else(|| DbError::Other("the fixture found no 2551Q return".to_owned()))?;
    if !matches!(queued.status, FilingStatus::Queued) {
        return Err(DbError::Other(
            "the fixture can stage only a queued 2551Q".to_owned(),
        ));
    }
    let claim = db.claim_queued_2551q_submission(
        tin,
        taxable_year,
        quarter,
        &queued.queued_submission_fingerprint,
        &queued.next_retry_at,
        queued.submission_attempts,
    )?;
    let Claim2551QSubmissionResult::Claimed { draft, token } = claim else {
        return Err(DbError::Other(
            "the fixture's queued row could not be claimed".to_owned(),
        ));
    };
    if !db.mark_claimed_2551q_put_started(tin, taxable_year, quarter, &token)? {
        return Err(DbError::Other(
            "the fixture's claim could not be marked mid-upload".to_owned(),
        ));
    }
    let mut finished = draft;
    finished.transition_to_submitted(filename, false);
    finished.submitted_via_relay = false;
    finished.relay_receipt = Some(relay_receipt);
    finished.relay_ticket_jti = Some(relay_ticket_jti);
    db.finish_claimed_2551q_submission(&finished, &token)?;
    Ok(finished)
}
