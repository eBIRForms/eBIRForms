//! What the screens say about a return's send: one pure rule ([`send_state`])
//! over the facts a stored return keeps ([`SendFacts`]), built from each
//! storage shape by one helper ([`facts_of_lifecycle`], [`facts_of_1601c`],
//! [`facts_of_2551q`]). `screen_form_open` and `list_returns` answer it as
//! `send` ([`stored_send`]).

use bir_core::db::Database;
use bir_core::forms::form_1601c::Form1601CDraft;
use bir_core::forms::form_2551q::Form2551QDraft;
use bir_core::forms::queueable::{QueueableKind, SubmissionLifecycle};
use bir_core::forms::{FilingStatus, FormDraftSummary};
use serde::Serialize;
use serde_json::Value;

/// The line of a return the worker is sending now.
pub const SENDING_LINE: &str = "Sending now. Keep Buwiz Forms open.";
/// The line of a Queued return with no reason kept.
pub const QUEUED_LINE: &str = "Queued to send.";
/// The line of a Submitted test send: the app's one sentence for it, the
/// one the OS notice says too (bir-core). A Confirmed dry run reads as filed.
pub const TEST_SENT_LINE: &str = bir_core::background_cron::TEST_SENT_LINE;
/// The line of a send the Buwiz relay gave a receipt for.
pub const SENT_LINE: &str =
    "Sent to the BIR through Buwiz. Waiting for the BIR's confirmation email.";
/// The line of a feed-path send whose confirmation is read in this Buwiz
/// account.
pub const FEED_SENT_LINE: &str =
    "Sent to the BIR through Buwiz. Waiting for the BIR's confirmation in your Buwiz account.";
/// The line of a send whose only confirmation goes to the TIN owner's Buwiz
/// account. It never waits for this account's mailbox or feed.
pub const OWNER_SENT_LINE: &str =
    "The BIR's confirmation for this return goes to the TIN owner's Buwiz account.";
/// The line of a claimed return whose relay send the worker is asking Buwiz about.
pub const CHECKING_LINE: &str =
    "Checking with Buwiz whether this return was sent. Keep Buwiz Forms open.";
/// The line of an unclaimed restored or moved return whose stored send evidence means the worker never sends it again.
pub const RESTORE_HELD_LINE: &str = "A restored copy shows a send may already have started. It is held so it cannot be filed twice; check whether that send finished, or cancel the queue and queue it again yourself.";
/// The line of a claimed restored or moved return whose interrupted upload the person can reconcile.
pub const RESTORE_HELD_CLAIMED_LINE: &str = "A restored copy shows a send may already have started. It is held so it cannot be filed twice; check whether that send finished, then tell the app whether the email came.";

/// What one stored return says about its send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendFacts<'a> {
    pub status: &'a FilingStatus,
    /// A network claim is held (its token or its time is set).
    pub claimed: bool,
    /// The claim's PUT started (`submission_put_started_at`).
    pub put_started: bool,
    /// This process's submission worker holds the return's job key now.
    pub in_flight: bool,
    pub attempts: u32,
    /// The stored reason: `submission_error`, or 2551Q's `last_error`.
    pub reason: Option<&'a str>,
    pub next_retry_at: Option<&'a str>,
    pub submitted_dry_run: bool,
    pub has_relay_receipt: bool,
    /// The only confirmation goes to the TIN owner's Buwiz account.
    pub confirmation_owner_only: bool,
    /// The return was sent to its own Buwiz confirmation address, so its
    /// confirmation arrives in this account's feed rather than the email path.
    pub confirmation_feed: bool,
    /// The worker keeps a relay send it did not see end (`relay_pending`): it
    /// asks Buwiz how it ended.
    pub relay_pending: bool,
    /// The pending send belongs to a server the saved sign-in has left (or no sign-in remains).
    pub server_left: bool,
    /// A restore or move found send evidence on this row; it is never sent again automatically.
    pub restored_send_hold: bool,
}

/// What the screens show about a return's send (`send` in `screen_form_open`
/// and in each `list_returns` row).
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct SendState {
    /// queued | sending | checking | waiting | held | needs_attention | refused | sent | test_sent
    pub stage: &'static str,
    /// The sentence the person reads.
    pub line: String,
    /// The code the reason ended in (`tin_not_active`), refused only.
    pub code: Option<String>,
    /// When the worker tries again (held and waiting).
    pub next_try_at: Option<String>,
    /// The person may answer whether the BIR's email came (`resolve_unknown_send`).
    pub can_resolve: bool,
}

impl std::fmt::Debug for SendState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SendState")
            .field("stage", &self.stage)
            .field("line", &"•••")
            .field("code", &self.code)
            .field("next_try_at", &self.next_try_at)
            .field("can_resolve", &self.can_resolve)
            .finish()
    }
}

impl SendState {
    fn new(stage: &'static str, line: impl Into<String>) -> Self {
        Self {
            stage,
            line: line.into(),
            code: None,
            next_try_at: None,
            can_resolve: false,
        }
    }
}

/// A stored reason split into its text and its trailing ` (code)` (lower case
/// letters and `_` in final brackets, after a space or alone), the way
/// `bir_submit::wire::TinRefusal::from_reason` reads it.
pub fn split_reason(reason: &str) -> (&str, Option<&str>) {
    let trimmed = reason.trim();
    let coded = (|| {
        let inner = trimmed.strip_suffix(')')?;
        let open = inner.rfind('(')?;
        let message = &inner[..open];
        if !(message.is_empty() || message.ends_with(char::is_whitespace)) {
            return None;
        }
        let code = &inner[open + 1..];
        let is_code = !code.is_empty()
            && code
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_');
        is_code.then(|| (message.trim_end(), code))
    })();
    match coded {
        Some((message, code)) => (message, Some(code)),
        None => (trimmed, None),
    }
}

/// A stored reason as the person reads it. The Buwiz server's sentences are
/// written for the person and pass through; the worker's own notes are not
/// (they say "claim", "PUT", "SFTP", "relay"), so the ones it can leave on a
/// Draft or an unclaimed Queued return are said in plain words here.
pub fn plain_reason(text: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    const NOTES: [(&str, &str); 5] = [
        (
            "Claim lease expired before PUT started",
            "Sending was interrupted before it started.",
        ),
        (
            "BIR SFTP session failed before upload",
            "Could not connect to send this return.",
        ),
        ("Submission outcome pending", "Sending was interrupted."),
        ("the relay is unavailable", "The test relay did not answer."),
        (
            "the relay refused the submission",
            "The test relay refused this return.",
        ),
    ];
    for (note, plain) in NOTES {
        if text.starts_with(note) {
            return Cow::Borrowed(plain);
        }
    }
    Cow::Borrowed(text)
}

/// The send state of a return, or `None` where the screens keep what they
/// show today (a Draft with no reason, a Submitted return without a relay
/// receipt, Confirmed, Paid). The rules, in order:
/// 1. Draft with a reason: `refused` (except the reason a person's own
///    "It did not arrive" leaves, which is no refusal: `None`).
/// 2. Queued, claimed, in flight: `sending`.
/// 3. Queued, claimed, not in flight: `checking` while the worker keeps a
///    relay send it did not see end (it asks Buwiz; nothing for a person to
///    answer yet); else `needs_attention`, resolvable, when its upload started
///    (the BIR may have it); `queued` when it never did (nothing left this
///    computer: the worker takes it again by itself when the claim's time runs
///    out, and there is nothing for a person to answer).
/// 4. Queued, unclaimed, a reason, no try counted: `held`.
/// 5. Queued, unclaimed, a reason, tries counted: `waiting`.
/// 6. Queued, unclaimed, no reason: `queued`.
/// 7. Submitted as a dry run: `test_sent`.
/// 8. Submitted with a relay receipt: `sent`.
pub fn send_state(facts: &SendFacts) -> Option<SendState> {
    let reason = facts.reason.map(str::trim).filter(|text| !text.is_empty());
    let next_try_at = facts.next_retry_at.map(str::to_string);
    match facts.status {
        FilingStatus::Draft => {
            let reason = reason?;
            if reason
                == bir_core::db::abandoned_claim_audit(bir_core::db::ABANDONED_CLAIM_RELEASE_REASON)
            {
                return None;
            }
            let (line, code) = split_reason(reason);
            let mut state = SendState::new("refused", plain_reason(line));
            state.code = code.map(str::to_string);
            Some(state)
        }
        FilingStatus::Queued if facts.restored_send_hold && facts.claimed => {
            Some(if facts.in_flight {
                SendState::new("sending", SENDING_LINE)
            } else if facts.relay_pending {
                SendState::new("checking", CHECKING_LINE)
            } else if !facts.put_started {
                SendState::new("held", RESTORE_HELD_LINE)
            } else {
                let mut state = SendState::new("needs_attention", RESTORE_HELD_CLAIMED_LINE);
                state.can_resolve = true;
                state
            })
        }
        FilingStatus::Queued if facts.restored_send_hold => {
            Some(SendState::new("held", RESTORE_HELD_LINE))
        }
        FilingStatus::Queued if facts.claimed => Some(if facts.server_left {
            let mut state = SendState::new("waiting", "Waiting for the server you left.");
            state.can_resolve = true;
            state
        } else if facts.in_flight {
            SendState::new("sending", SENDING_LINE)
        } else if facts.relay_pending {
            SendState::new("checking", CHECKING_LINE)
        } else if !facts.put_started {
            SendState::new("queued", QUEUED_LINE)
        } else {
            let mut state = SendState::new(
                "needs_attention",
                bir_core::background_cron::OUTCOME_UNKNOWN,
            );
            state.can_resolve = true;
            state
        }),
        FilingStatus::Queued => Some(match reason {
            None => SendState::new("queued", QUEUED_LINE),
            Some(reason) => {
                let (text, _) = split_reason(reason);
                let text = plain_reason(text);
                let text = text.as_ref();
                let mut state = if facts.attempts == 0 {
                    SendState::new("held", text)
                } else {
                    let stop = if text.ends_with(['.', '!', '?']) {
                        ""
                    } else {
                        "."
                    };
                    SendState::new(
                        "waiting",
                        format!("Not sent yet: {text}{stop} It tries again by itself."),
                    )
                };
                state.next_try_at = next_try_at;
                state
            }
        }),
        FilingStatus::Submitted if facts.submitted_dry_run => {
            Some(SendState::new("test_sent", TEST_SENT_LINE))
        }
        FilingStatus::Submitted if facts.has_relay_receipt => Some(SendState::new(
            "sent",
            if facts.confirmation_owner_only {
                OWNER_SENT_LINE
            } else if facts.confirmation_feed {
                FEED_SENT_LINE
            } else {
                SENT_LINE
            },
        )),
        _ => None,
    }
}

/// Whether the saved sign-in has left the server a pending relay send belongs to. A read error
/// is not evidence of leaving: it never changes what a filing says.
fn relay_pending_server_left(pending: Option<&str>) -> bool {
    let saved = bir_core::cloud_account::load_stored_account_shared()
        .ok()
        .map(|saved| saved.map(|saved| saved.server_url));
    relay_pending_server_left_for(pending, saved.as_ref().map(|saved| saved.as_deref()))
}

/// The pure half of [`relay_pending_server_left`]: `Some(None)` is signed out, `Some(Some(_))`
/// the saved server, and `None` a read error (never evidence that a server was left).
fn relay_pending_server_left_for(pending: Option<&str>, saved: Option<Option<&str>>) -> bool {
    let (Some(pending), Some(saved)) = (pending, saved) else {
        return false;
    };
    let Some(server) = serde_json::from_str::<serde_json::Value>(pending)
        .ok()
        .and_then(|value| value.get("server")?.as_str().map(str::to_owned))
    else {
        return false;
    };
    let Some(saved) = saved else {
        return false;
    };
    let (Ok(saved), Ok(pending)) = (
        bir_core::rooms::room_origin(saved),
        bir_core::rooms::room_origin(&server),
    ) else {
        return false;
    };
    saved != pending
}

/// The facts of a return on the generic submission path.
pub fn facts_of_lifecycle(lifecycle: &SubmissionLifecycle, in_flight: bool) -> SendFacts<'_> {
    SendFacts {
        status: &lifecycle.status,
        claimed: !lifecycle.is_unclaimed(),
        put_started: lifecycle.submission_put_started_at.is_some(),
        in_flight,
        attempts: lifecycle.submission_attempts,
        reason: lifecycle.submission_error.as_deref(),
        next_retry_at: lifecycle.next_retry_at.as_deref(),
        submitted_dry_run: lifecycle.submitted_dry_run,
        has_relay_receipt: lifecycle.relay_receipt.is_some(),
        confirmation_owner_only: lifecycle.confirmation_owner_only,
        confirmation_feed: lifecycle
            .submission_filename
            .as_deref()
            .is_some_and(bir_core::confirmations::feed_path_submission_filename),
        relay_pending: lifecycle.relay_pending.is_some(),
        server_left: relay_pending_server_left(lifecycle.relay_pending.as_deref()),
        restored_send_hold: lifecycle.restored_send_hold,
    }
}

/// The facts of a 1601C (its lifecycle is inline).
pub fn facts_of_1601c(draft: &Form1601CDraft, in_flight: bool) -> SendFacts<'_> {
    SendFacts {
        status: &draft.status,
        claimed: draft.submission_claim_token.is_some() || draft.submission_claimed_at.is_some(),
        put_started: draft.submission_put_started_at.is_some(),
        in_flight,
        attempts: draft.submission_attempts,
        reason: draft.submission_error.as_deref(),
        next_retry_at: draft.next_retry_at.as_deref(),
        submitted_dry_run: draft.submitted_dry_run,
        has_relay_receipt: draft.relay_receipt.is_some(),
        confirmation_owner_only: draft.confirmation_owner_only,
        confirmation_feed: draft
            .submission_filename
            .as_deref()
            .is_some_and(bir_core::confirmations::feed_path_submission_filename),
        relay_pending: draft.relay_pending.is_some(),
        server_left: relay_pending_server_left(draft.relay_pending.as_deref()),
        restored_send_hold: draft.restored_send_hold,
    }
}

/// The facts of a 2551Q (its lifecycle is inline; its reason is `last_error`).
pub fn facts_of_2551q(draft: &Form2551QDraft, in_flight: bool) -> SendFacts<'_> {
    SendFacts {
        status: &draft.status,
        claimed: draft.submission_claim_token.is_some() || draft.submission_claimed_at.is_some(),
        put_started: draft.submission_put_started_at.is_some(),
        in_flight,
        attempts: draft.submission_attempts,
        reason: draft.last_error.as_deref(),
        next_retry_at: draft.next_retry_at.as_deref(),
        submitted_dry_run: draft.submitted_dry_run,
        has_relay_receipt: draft.relay_receipt.is_some(),
        confirmation_owner_only: draft.confirmation_owner_only,
        confirmation_feed: draft
            .submission_filename
            .as_deref()
            .is_some_and(bir_core::confirmations::feed_path_submission_filename),
        relay_pending: draft.relay_pending.is_some(),
        server_left: relay_pending_server_left(draft.relay_pending.as_deref()),
        restored_send_hold: draft.restored_send_hold,
    }
}

/// Whether this process's submission worker is sending the return now: it
/// holds the return's job key ([`bir_core::background_cron::submission_job_key`]).
pub fn in_flight(summary: &FormDraftSummary) -> bool {
    let key = bir_core::background_cron::submission_job_key(
        &summary.form_code,
        &summary.tin,
        summary.taxable_year,
        summary.month,
        summary.quarter,
    );
    let key = bir_core::background_cron::room_job_key(&crate::open_room::job_key_prefix(), &key);
    bir_core::background_cron::get_active_jobs()
        .lock()
        .map(|jobs| jobs.contains(&key))
        .unwrap_or(false)
}

/// The send state of a stored return (its summary and stored JSON). `None`
/// for a form that is never queued and for stored JSON its shape cannot read.
pub fn send_of_stored(summary: &FormDraftSummary, json: &str) -> Option<SendState> {
    // Rule 9 needs no read of the JSON.
    if matches!(summary.status, FilingStatus::Confirmed | FilingStatus::Paid) {
        return None;
    }
    let flying = in_flight(summary);
    match summary.form_code.as_str() {
        "2551Q" => crate::screen_form_module::out_of_line(|| {
            let draft: Form2551QDraft = serde_json::from_str(json).ok()?;
            send_state(&facts_of_2551q(&draft, flying))
        }),
        "1601C" => crate::screen_form_module::out_of_line(|| {
            let draft: Form1601CDraft = serde_json::from_str(json).ok()?;
            send_state(&facts_of_1601c(&draft, flying))
        }),
        code => {
            QueueableKind::from_form_code(code)?;
            // Every generic form flattens its lifecycle into the stored JSON.
            let lifecycle: SubmissionLifecycle = serde_json::from_str(json).ok()?;
            send_state(&facts_of_lifecycle(&lifecycle, flying))
        }
    }
}

fn unverified_receipt_send(
    db: &Database,
    status: &FilingStatus,
    submission_filename: Option<&str>,
) -> Result<Option<SendState>, bir_core::db::DbError> {
    if !matches!(status, FilingStatus::Submitted) {
        return Ok(None);
    }
    let Some(filename) = submission_filename else {
        return Ok(None);
    };
    let Some(receipt) = db
        .get_submission_receipts_by_filename(filename)?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    let Some(verdict) = receipt.authentication.clone() else {
        return Ok(None);
    };
    if bir_core::receipt_auth::receipt_is_authenticated(&verdict)
        == bir_core::receipt_auth::Authenticity::Verified
    {
        return Ok(None);
    }
    let reason = bir_core::receipt_auth::receipt_authentication_reason(&verdict);
    Ok(Some(SendState::new(
        "receipt_unverified",
        format!("Receipt email received, not verified: {reason}."),
    )))
}

fn send_of_stored_with_receipts(
    db: &Database,
    summary: &FormDraftSummary,
    json: &str,
) -> Result<Option<SendState>, bir_core::db::DbError> {
    if matches!(summary.status, FilingStatus::Confirmed | FilingStatus::Paid) {
        return Ok(None);
    }
    let flying = in_flight(summary);
    // The owner's letters come here too while their mail is lent.
    let say = |mut facts: SendFacts<'_>| {
        facts.confirmation_owner_only =
            !db.letter_comes_here(&summary.tin, facts.confirmation_owner_only);
        send_state(&facts)
    };
    match summary.form_code.as_str() {
        "2551Q" => crate::screen_form_module::out_of_line(|| {
            let Ok(draft) = serde_json::from_str::<Form2551QDraft>(json) else {
                return Ok(None);
            };
            if let Some(state) =
                unverified_receipt_send(db, &draft.status, draft.submission_filename.as_deref())?
            {
                return Ok(Some(state));
            }
            Ok(say(facts_of_2551q(&draft, flying)))
        }),
        "1601C" => crate::screen_form_module::out_of_line(|| {
            let Ok(draft) = serde_json::from_str::<Form1601CDraft>(json) else {
                return Ok(None);
            };
            if let Some(state) =
                unverified_receipt_send(db, &draft.status, draft.submission_filename.as_deref())?
            {
                return Ok(Some(state));
            }
            Ok(say(facts_of_1601c(&draft, flying)))
        }),
        code => {
            let Some(kind) = QueueableKind::from_form_code(code) else {
                return Ok(None);
            };
            let _ = kind;
            let Ok(lifecycle) = serde_json::from_str::<SubmissionLifecycle>(json) else {
                return Ok(None);
            };
            if let Some(state) = unverified_receipt_send(
                db,
                &lifecycle.status,
                lifecycle.submission_filename.as_deref(),
            )? {
                return Ok(Some(state));
            }
            Ok(say(facts_of_lifecycle(&lifecycle, flying)))
        }
    }
}

/// `send` of the stored return `draft_id`: the JSON of its [`SendState`], or
/// null.
pub fn stored_send(db: &Database, draft_id: i64) -> Result<Value, bir_core::db::DbError> {
    let Some((summary, json)) = db.draft_summary_and_json(draft_id)? else {
        return Ok(Value::Null);
    };
    Ok(
        send_of_stored_with_receipts(db, &summary, &json)?.map_or(Value::Null, |state| {
            serde_json::to_value(state).unwrap_or(Value::Null)
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_core::background_cron::OUTCOME_UNKNOWN;

    const UNTIL: &str = "2026-11-24T07:40:00+00:00";

    fn facts(status: &FilingStatus) -> SendFacts<'_> {
        SendFacts {
            status,
            claimed: false,
            put_started: false,
            in_flight: false,
            attempts: 0,
            reason: None,
            next_retry_at: None,
            submitted_dry_run: false,
            has_relay_receipt: false,
            confirmation_owner_only: false,
            confirmation_feed: false,
            relay_pending: false,
            server_left: false,
            restored_send_hold: false,
        }
    }

    fn state(
        stage: &'static str,
        line: &str,
        code: Option<&str>,
        next: Option<&str>,
        resolve: bool,
    ) -> Option<SendState> {
        Some(SendState {
            stage,
            line: line.to_string(),
            code: code.map(str::to_string),
            next_try_at: next.map(str::to_string),
            can_resolve: resolve,
        })
    }

    fn lifecycle_summary() -> FormDraftSummary {
        FormDraftSummary {
            id: 1,
            tin: "00012345300000".to_string(),
            form_code: "1701Q".to_string(),
            taxable_year: 2026,
            quarter: Some(1),
            month: None,
            status: FilingStatus::Submitted,
            updated_at: "2026-11-13T07:05:00Z".to_string(),
        }
    }

    fn receipt_confirmation(filename: &str) -> bir_core::receipt::BirReceiptConfirmation {
        bir_core::receipt::BirReceiptConfirmation {
            filename: filename.to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 13, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "receipt".to_string(),
            raw_html: None,
        }
    }

    #[test]
    fn a_feed_path_send_waits_for_the_buwiz_confirmation_not_an_email() {
        let mut feed = facts(&FilingStatus::Submitted);
        feed.has_relay_receipt = true;
        feed.confirmation_feed = true;
        assert_eq!(send_state(&feed).unwrap().line, FEED_SENT_LINE);

        let mut email = facts(&FilingStatus::Submitted);
        email.has_relay_receipt = true;
        assert_eq!(send_state(&email).unwrap().line, SENT_LINE);
    }

    #[test]
    fn an_unverified_receipt_is_shown_on_the_submitted_return() {
        let db = Database::open_ephemeral().unwrap();
        let filename = "00012345300000-1701Qv2018-122026Q1.xml";
        db.save_submission_receipt_with_email_date_and_authentication(
            &receipt_confirmation(filename),
            None,
            Some(&bir_core::receipt_auth::ReceiptAuthenticationVerdict::default()),
        )
        .unwrap();
        let lifecycle = SubmissionLifecycle {
            status: FilingStatus::Submitted,
            relay_receipt: Some("relay-receipt".to_string()),
            submission_filename: Some(filename.to_string()),
            ..SubmissionLifecycle::default()
        };
        let json = serde_json::to_string(&lifecycle).unwrap();
        let state = super::send_of_stored_with_receipts(&db, &lifecycle_summary(), &json)
            .unwrap()
            .unwrap();
        assert_eq!(state.stage, "receipt_unverified");
        assert!(
            state
                .line
                .starts_with("Receipt email received, not verified: "),
            "{}",
            state.line
        );
        assert!(
            state.line.contains("did not leave usable"),
            "{}",
            state.line
        );
    }

    #[test]
    fn null_receipt_evidence_means_not_checked_and_has_no_unverified_stage() {
        let db = Database::open_ephemeral().unwrap();
        let filename = "00012345300000-1701Qv2018-122026Q1.xml";
        db.save_submission_receipt_with_email_date(&receipt_confirmation(filename), None)
            .unwrap();
        let lifecycle = SubmissionLifecycle {
            status: FilingStatus::Submitted,
            relay_receipt: Some("relay-receipt".to_string()),
            submission_filename: Some(filename.to_string()),
            ..SubmissionLifecycle::default()
        };
        let json = serde_json::to_string(&lifecycle).unwrap();
        assert!(
            super::send_of_stored_with_receipts(&db, &lifecycle_summary(), &json)
                .unwrap()
                .is_none_or(|state| state.stage != "receipt_unverified")
        );
    }

    #[test]
    fn a_restore_held_send_says_why_and_what_the_person_can_do() {
        let mut facts = facts(&FilingStatus::Queued);
        facts.restored_send_hold = true;
        let state = send_state(&facts).expect("a restore-held row has a visible state");
        assert_eq!(state.stage, "held");
        assert_eq!(
            state.line,
            "A restored copy shows a send may already have started. It is held so it cannot be filed twice; check whether that send finished, or cancel the queue and queue it again yourself."
        );
    }

    #[test]
    fn a_claimed_restore_held_send_keeps_the_human_exit() {
        let mut facts = facts(&FilingStatus::Queued);
        facts.restored_send_hold = true;
        facts.claimed = true;
        facts.put_started = true;
        let state = send_state(&facts).expect("a claimed restore-held row has a visible state");
        assert_eq!(state.stage, "needs_attention");
        assert!(
            state.can_resolve,
            "the person can answer whether the email came"
        );
        assert_eq!(
            state.line,
            "A restored copy shows a send may already have started. It is held so it cannot be filed twice; check whether that send finished, then tell the app whether the email came."
        );
    }

    #[test]
    fn a_claimed_restore_held_send_keeps_the_workers_live_states() {
        for (in_flight, relay_pending, stage, line) in [
            (true, false, "sending", SENDING_LINE),
            (false, true, "checking", CHECKING_LINE),
        ] {
            let mut facts = facts(&FilingStatus::Queued);
            facts.restored_send_hold = true;
            facts.claimed = true;
            facts.put_started = true;
            facts.in_flight = in_flight;
            facts.relay_pending = relay_pending;
            let state = send_state(&facts).expect("a claimed restore-held row has a visible state");
            assert_eq!(state.stage, stage);
            assert_eq!(state.line, line);
            assert!(!state.can_resolve);
        }
    }

    #[test]
    fn a_claimed_restore_held_send_that_never_started_is_held_with_a_cancel() {
        let mut facts = facts(&FilingStatus::Queued);
        facts.restored_send_hold = true;
        facts.claimed = true;
        facts.put_started = false;
        let state = send_state(&facts).expect("a claimed restore-held row has a visible state");
        assert_eq!(state.stage, "held");
        assert_eq!(state.line, RESTORE_HELD_LINE);
        assert!(!state.can_resolve);
    }

    #[test]
    fn an_owner_only_sent_return_does_not_wait_for_this_accounts_confirmation() {
        let mut facts = facts(&FilingStatus::Submitted);
        facts.has_relay_receipt = true;
        facts.confirmation_owner_only = true;
        let state = send_state(&facts).expect("a sent row has a visible state");
        assert_eq!(state.stage, "sent");
        assert_eq!(state.line, OWNER_SENT_LINE);
        assert!(!state.line.contains("confirmation email"));
        facts.confirmation_owner_only = false;
        assert_eq!(send_state(&facts).expect("sent").line, SENT_LINE);
    }

    #[test]
    fn every_rule_and_the_boundaries_between_them() {
        use FilingStatus::*;
        let released =
            bir_core::db::abandoned_claim_audit(bir_core::db::ABANDONED_CLAIM_RELEASE_REASON);
        let unknown = format!("{OUTCOME_UNKNOWN} (the upload timed out)");
        type Case<'a> = (&'a str, SendFacts<'a>, Option<SendState>);
        let rows: Vec<Case> = vec![
            // 1. Draft.
            ("draft, no reason", facts(&Draft), None),
            (
                "draft, blank reason",
                SendFacts {
                    reason: Some("  "),
                    ..facts(&Draft)
                },
                None,
            ),
            (
                "draft refused with a code",
                SendFacts {
                    reason: Some("This TIN is not on your Buwiz account. (tin_not_active)"),
                    ..facts(&Draft)
                },
                state(
                    "refused",
                    "This TIN is not on your Buwiz account.",
                    Some("tin_not_active"),
                    None,
                    false,
                ),
            ),
            (
                "draft refused without a code",
                SendFacts {
                    reason: Some("The file does not match its name."),
                    ..facts(&Draft)
                },
                state(
                    "refused",
                    "The file does not match its name.",
                    None,
                    None,
                    false,
                ),
            ),
            (
                "draft: brackets that are no code stay in the line",
                SendFacts {
                    reason: Some("Refused (HTTP 403)"),
                    ..facts(&Draft)
                },
                state("refused", "Refused (HTTP 403)", None, None, false),
            ),
            (
                "draft: a code glued to the word is no code",
                SendFacts {
                    reason: Some("Refused(tin_not_active)"),
                    ..facts(&Draft)
                },
                state("refused", "Refused(tin_not_active)", None, None, false),
            ),
            (
                "draft a person released after no email came",
                SendFacts {
                    reason: Some(&released),
                    ..facts(&Draft)
                },
                None,
            ),
            (
                "draft: a stale claim or count does not matter",
                SendFacts {
                    reason: Some("No. (tin_needs_fix)"),
                    claimed: true,
                    attempts: 3,
                    ..facts(&Draft)
                },
                state("refused", "No.", Some("tin_needs_fix"), None, false),
            ),
            // 2 and 3. Queued and claimed.
            (
                "claimed, in flight",
                SendFacts {
                    claimed: true,
                    put_started: true,
                    in_flight: true,
                    reason: Some("Submission outcome pending."),
                    ..facts(&Queued)
                },
                state("sending", SENDING_LINE, None, None, false),
            ),
            (
                "claimed, in flight before PUT",
                SendFacts {
                    claimed: true,
                    in_flight: true,
                    ..facts(&Queued)
                },
                state("sending", SENDING_LINE, None, None, false),
            ),
            (
                "claimed, not in flight: unknown outcome",
                SendFacts {
                    claimed: true,
                    put_started: true,
                    reason: Some(&unknown),
                    next_retry_at: Some(UNTIL),
                    attempts: 2,
                    ..facts(&Queued)
                },
                state("needs_attention", OUTCOME_UNKNOWN, None, None, true),
            ),
            (
                "claimed, not in flight, a relay send noted: Buwiz is asked, nothing to answer",
                SendFacts {
                    claimed: true,
                    put_started: true,
                    relay_pending: true,
                    reason: Some(&unknown),
                    ..facts(&Queued)
                },
                state("checking", CHECKING_LINE, None, None, false),
            ),
            (
                "claimed, in flight with a relay send noted: sending",
                SendFacts {
                    claimed: true,
                    put_started: true,
                    relay_pending: true,
                    in_flight: true,
                    ..facts(&Queued)
                },
                state("sending", SENDING_LINE, None, None, false),
            ),
            (
                "unclaimed: a stale noted send says nothing",
                SendFacts {
                    relay_pending: true,
                    ..facts(&Queued)
                },
                state("queued", QUEUED_LINE, None, None, false),
            ),
            (
                "claimed, not in flight, no PUT: nothing left this computer, nothing to answer",
                SendFacts {
                    claimed: true,
                    reason: Some("Submission outcome pending. Automatic retry is disabled"),
                    ..facts(&Queued)
                },
                state("queued", QUEUED_LINE, None, None, false),
            ),
            (
                "claimed, not in flight, PUT started, no reason",
                SendFacts {
                    claimed: true,
                    put_started: true,
                    ..facts(&Queued)
                },
                state("needs_attention", OUTCOME_UNKNOWN, None, None, true),
            ),
            (
                "unclaimed after an interrupted claim: the worker's note in plain words",
                SendFacts {
                    reason: Some(
                        "Claim lease expired before PUT started; retrying the same authorized task",
                    ),
                    next_retry_at: Some(UNTIL),
                    ..facts(&Queued)
                },
                state(
                    "held",
                    "Sending was interrupted before it started.",
                    None,
                    Some(UNTIL),
                    false,
                ),
            ),
            (
                "a Draft after five failed connections: plain words, no jargon",
                SendFacts {
                    reason: Some(
                        "BIR SFTP session failed before upload (no PUT attempted): timeout",
                    ),
                    ..facts(&Draft)
                },
                state(
                    "refused",
                    "Could not connect to send this return.",
                    None,
                    None,
                    false,
                ),
            ),
            // 4, 5 and 6. Queued and unclaimed.
            (
                "held, no try counted",
                SendFacts {
                    reason: Some("Buwiz is holding sends for now. (send_held)"),
                    next_retry_at: Some(UNTIL),
                    ..facts(&Queued)
                },
                state(
                    "held",
                    "Buwiz is holding sends for now.",
                    None,
                    Some(UNTIL),
                    false,
                ),
            ),
            (
                "held without a time",
                SendFacts {
                    reason: Some("Sign in to send returns."),
                    ..facts(&Queued)
                },
                state("held", "Sign in to send returns.", None, None, false),
            ),
            (
                "waiting after one try, the reason with its full stop",
                SendFacts {
                    reason: Some("BIR is not accepting returns right now. (bir_offline)"),
                    attempts: 1,
                    next_retry_at: Some(UNTIL),
                    ..facts(&Queued)
                },
                state(
                    "waiting",
                    "Not sent yet: BIR is not accepting returns right now. It tries again by itself.",
                    None,
                    Some(UNTIL),
                    false,
                ),
            ),
            (
                "waiting, a full stop put after the reason",
                SendFacts {
                    reason: Some("BIR's upload server did not answer"),
                    attempts: 4,
                    next_retry_at: Some(UNTIL),
                    ..facts(&Queued)
                },
                state(
                    "waiting",
                    "Not sent yet: BIR's upload server did not answer. It tries again by itself.",
                    None,
                    Some(UNTIL),
                    false,
                ),
            ),
            (
                "queued, nothing kept",
                SendFacts {
                    next_retry_at: Some(UNTIL),
                    ..facts(&Queued)
                },
                state("queued", QUEUED_LINE, None, None, false),
            ),
            (
                "queued, a blank reason is none",
                SendFacts {
                    reason: Some(""),
                    attempts: 2,
                    ..facts(&Queued)
                },
                state("queued", QUEUED_LINE, None, None, false),
            ),
            (
                "queued, in flight before the claim",
                SendFacts {
                    in_flight: true,
                    ..facts(&Queued)
                },
                state("queued", QUEUED_LINE, None, None, false),
            ),
            // 7, 8 and 9. Submitted and later.
            (
                "dry run",
                SendFacts {
                    submitted_dry_run: true,
                    ..facts(&Submitted)
                },
                state("test_sent", TEST_SENT_LINE, None, None, false),
            ),
            (
                "dry run with a receipt is still a test",
                SendFacts {
                    submitted_dry_run: true,
                    has_relay_receipt: true,
                    ..facts(&Submitted)
                },
                state("test_sent", TEST_SENT_LINE, None, None, false),
            ),
            (
                "sent with a receipt",
                SendFacts {
                    has_relay_receipt: true,
                    ..facts(&Submitted)
                },
                state("sent", SENT_LINE, None, None, false),
            ),
            ("submitted without a receipt", facts(&Submitted), None),
            (
                "confirmed",
                SendFacts {
                    has_relay_receipt: true,
                    submitted_dry_run: true,
                    ..facts(&Confirmed)
                },
                None,
            ),
            (
                "paid",
                SendFacts {
                    has_relay_receipt: true,
                    reason: Some("x (code)"),
                    ..facts(&Paid)
                },
                None,
            ),
        ];
        for (name, facts, want) in rows {
            assert_eq!(send_state(&facts), want, "{name}");
        }
    }

    #[test]
    fn a_reason_splits_into_its_text_and_its_trailing_code() {
        assert_eq!(
            split_reason("Text. (tin_unverified)"),
            ("Text.", Some("tin_unverified"))
        );
        assert_eq!(
            split_reason("(account_banned)"),
            ("", Some("account_banned"))
        );
        assert_eq!(split_reason("  Text (a_b) "), ("Text", Some("a_b")));
        assert_eq!(split_reason("Text (Tin)"), ("Text (Tin)", None));
        assert_eq!(split_reason("Text (tin 2)"), ("Text (tin 2)", None));
        assert_eq!(split_reason("Text ()"), ("Text ()", None));
        assert_eq!(split_reason("Text"), ("Text", None));
    }

    /// #527 box 20: a relay send whose server was left is not an eternal "sending"/"checking"
    /// row. It is shown as waiting for that server and the person may clear it by hand through
    /// the existing unknown-send answer. The in-flight positive control keeps its own wording
    /// when the server was not left.
    #[test]
    fn a_send_for_a_server_left_is_waiting_and_manually_resolvable() {
        for in_flight in [false, true] {
            let send = send_state(&SendFacts {
                status: &FilingStatus::Queued,
                claimed: true,
                put_started: true,
                in_flight,
                relay_pending: true,
                server_left: true,
                ..facts(&FilingStatus::Queued)
            })
            .expect("a queued claimed send has a state");
            assert_eq!(send.stage, "waiting");
            assert_eq!(send.line, "Waiting for the server you left.");
            assert!(send.can_resolve, "no manual way to clear it");
        }
        let control = send_state(&SendFacts {
            status: &FilingStatus::Queued,
            claimed: true,
            put_started: true,
            in_flight: true,
            relay_pending: true,
            server_left: false,
            ..facts(&FilingStatus::Queued)
        })
        .expect("the control has a state");
        assert_eq!(control.stage, "sending");
        assert!(!control.can_resolve);
        let neutral = send_state(&SendFacts {
            status: &FilingStatus::Queued,
            claimed: true,
            put_started: true,
            in_flight: false,
            relay_pending: true,
            server_left: false,
            ..facts(&FilingStatus::Queued)
        })
        .expect("the neutral relay-pending state exists");
        assert_eq!(neutral.stage, "checking");
        assert!(!neutral.can_resolve);

        let pending = r#"{"submission_id":"s1","server":"https://server-a.example"}"#;
        assert!(relay_pending_server_left_for(
            Some(pending),
            Some(Some("https://server-b.example"))
        ));
        assert!(!relay_pending_server_left_for(Some(pending), Some(None)));
        for same in ["https://server-a.example/", "https://SERVER-A.example:443"] {
            assert!(!relay_pending_server_left_for(
                Some(pending),
                Some(Some(same))
            ));
        }
        assert!(!relay_pending_server_left_for(Some(pending), None));
        assert!(!relay_pending_server_left_for(
            Some(r#"{"submission_id":"s1"}"#),
            Some(None)
        ));
    }

    #[test]
    fn the_answer_has_the_declared_keys() {
        let value = serde_json::to_value(
            send_state(&SendFacts {
                claimed: true,
                put_started: true,
                ..facts(&FilingStatus::Queued)
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "stage": "needs_attention",
                "line": OUTCOME_UNKNOWN,
                "code": null,
                "next_try_at": null,
                "can_resolve": true,
            })
        );
    }
    #[test]
    fn send_state_debug_masks_invented_text() {
        let value = SendState {
            stage: "refused",
            line: "Juana Dela Cruz 123-456-789-000 juana@example.com".to_string(),
            code: Some("tin_not_active".to_string()),
            next_try_at: None,
            can_resolve: false,
        };
        let debug = format!("{value:?}");
        for raw in [
            "Juana Dela Cruz",
            "123-456-789-000",
            "123456789000",
            "juana@example.com",
        ] {
            assert!(!debug.contains(raw), "{raw} in {debug}");
        }
        assert!(debug.contains("•••"), "{debug}");
    }
}
