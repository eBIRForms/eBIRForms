//! BIR confirmations read from the account server.
//!
//! The feed item's `ticket` is the exact `jti` of one send. The item's TIN,
//! form, period and filename must agree with that ticketed draft before it can
//! confirm, so an original and an amendment sharing one filename never confirm
//! each other.

use crate::db::receipts::receipt_file_base;
use crate::db::{Database, DbError, ReceiptConfirmationOutcome, SubmittedRelayDraft};
use crate::receipt::BirReceiptConfirmation;

/// Whether this submission filename names the TIN root's own Buwiz address.
/// The filename is the send-time fact. A later profile or sharing change does
/// not move a return between the feed path and the mailbox path.
pub fn feed_path_submission_filename(filename: &str) -> bool {
    bir_submit::client::FileName::parse(filename)
        .is_some_and(|parts| parts.names_own_buwiz_confirmation())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmationMatchReport {
    pub confirmed: usize,
    /// For an original that was amended before its confirmation came.
    pub amended_original: usize,
    pub missing_time: usize,
    pub unmatched: usize,
}

fn local_bir_time(unix: i64) -> Option<(chrono::NaiveDate, chrono::NaiveTime)> {
    let utc = chrono::DateTime::from_timestamp(unix, 0)?;
    let philippines = chrono::FixedOffset::east_opt(8 * 3600)?;
    let local = utc.with_timezone(&philippines);
    Some((local.date_naive(), local.time()))
}

fn rfc3339_at(unix: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(unix, 0).map(|time| time.to_rfc3339())
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// Whether the `File name:` line of the BIR's mail names the file sent as
/// `filename`. The feed carries that line as the mail wrote it, and the BIR
/// leaves the `#address#` part out. A line that does carry an address must be
/// the whole name.
fn bir_line_names_file(line: &str, filename: &str) -> bool {
    line == filename
        || (!line.contains('#') && receipt_file_base(line) == receipt_file_base(filename))
}

/// The feed item's metadata must describe the exact draft its ticket matched.
/// It is not a second identity match — it is the guard that keeps an original
/// and an amendment sharing one filename from confirming each other. The row
/// never carries the full address; comparisons here use only TIN digits, form,
/// period and the filename.
fn item_describes_draft(
    item: &crate::db::AccountConfirmation,
    draft: &SubmittedRelayDraft,
) -> bool {
    let Some(filename) = draft.submission_filename.as_deref() else {
        return false;
    };
    let Some(parts) = bir_submit::client::FileName::parse(filename) else {
        return false;
    };
    let item_tin = digits(&item.tin);
    let draft_tin = digits(&parts.tin);
    item_tin.len() >= 9
        && draft_tin.len() >= 9
        && item_tin[..9] == draft_tin[..9]
        && item.form_type.as_deref() == Some(parts.form.as_str())
        && item.period.as_deref() == Some(parts.period.as_str())
        && item
            .file_name
            .as_deref()
            .is_some_and(|line| bir_line_names_file(line, filename))
}

fn receipt_for_match(
    draft: &SubmittedRelayDraft,
    item: &crate::db::AccountConfirmation,
) -> Option<BirReceiptConfirmation> {
    let filename = draft.submission_filename.as_deref()?;
    bir_submit::client::FileName::parse(filename)?;
    let (date_received, time_received) = local_bir_time(item.bir_received_at?)?;
    Some(BirReceiptConfirmation {
        filename: filename.to_owned(),
        date_received,
        time_received,
        source_from: None,
        raw_text: String::new(),
        raw_html: None,
    })
}

/// Match every cached ticketed item of one account against the sends on this
/// device. Rows that do not match stay cached and are tried again on a later
/// sync: the feed item can be stored before this device's send commit.
pub fn match_account_confirmations(
    db: &Database,
    server_url: &str,
    account_key: &str,
) -> Result<ConfirmationMatchReport, DbError> {
    let items = db.account_confirmations_for_match(server_url, account_key)?;
    if items.is_empty() {
        return Ok(ConfirmationMatchReport::default());
    }
    let drafts = db.submitted_relay_drafts()?;
    let mut report = ConfirmationMatchReport::default();
    for item in items {
        let Some(ticket) = item.ticket.as_deref() else {
            continue;
        };
        let matches: Vec<&SubmittedRelayDraft> = drafts
            .iter()
            .filter(|draft| draft.relay_ticket_jti == ticket)
            .collect();
        let [draft] = matches.as_slice() else {
            db.mark_account_confirmation(
                server_url,
                account_key,
                &item.id,
                "unmatched",
                None,
                None,
            )?;
            report.unmatched += 1;
            continue;
        };

        if !item_describes_draft(&item, draft) {
            db.mark_account_confirmation(
                server_url,
                account_key,
                &item.id,
                "unmatched",
                None,
                None,
            )?;
            report.unmatched += 1;
            continue;
        }

        db.note_mail_amended(server_url, account_key, &item.id, draft.is_amended)?;
        let Some(draft_id) = draft.draft_id else {
            // A kept original never changes: the item alone says that the BIR
            // confirmed it, and the amendment waits for its own.
            db.mark_account_confirmation(
                server_url,
                account_key,
                &item.id,
                "matched",
                Some(&draft.return_key),
                None,
            )?;
            report.amended_original += 1;
            continue;
        };
        if item.bir_received_at.is_none() {
            db.mark_account_confirmation(
                server_url,
                account_key,
                &item.id,
                "missing_time",
                Some(&draft.return_key),
                None,
            )?;
            report.missing_time += 1;
            continue;
        }

        let Some(receipt) = receipt_for_match(draft, &item) else {
            db.mark_account_confirmation(
                server_url,
                account_key,
                &item.id,
                "unmatched",
                None,
                None,
            )?;
            report.unmatched += 1;
            continue;
        };
        let outcome = {
            let tx = db.conn.unchecked_transaction()?;
            let (stored, is_new_receipt) = db.save_account_server_receipt(
                server_url,
                account_key,
                &item.id,
                &receipt,
                rfc3339_at(item.received_at).as_deref(),
            )?;
            let outcome = db.confirm_account_server_submission_from_receipt(&stored, draft_id);
            let confirmed = matches!(&outcome, Ok(ReceiptConfirmationOutcome::Confirmed));
            if !confirmed && is_new_receipt {
                if let Some(receipt_id) = stored.id {
                    db.conn.execute(
                        "DELETE FROM submission_receipts WHERE id = ?1",
                        rusqlite::params![receipt_id],
                    )?;
                }
            }
            let outcome = outcome?;
            if outcome == ReceiptConfirmationOutcome::Confirmed {
                db.mark_account_confirmation(
                    server_url,
                    account_key,
                    &item.id,
                    "matched",
                    Some(&draft.return_key),
                    stored.id,
                )?;
            } else {
                db.mark_account_confirmation(
                    server_url,
                    account_key,
                    &item.id,
                    "unmatched",
                    None,
                    None,
                )?;
            }
            tx.commit()?;
            outcome
        };
        if outcome == ReceiptConfirmationOutcome::Confirmed {
            report.confirmed += 1;
        } else {
            report.unmatched += 1;
        }
    }
    Ok(report)
}

/// The readable parts of one raw confirmation email. The raw bytes stay in
/// the device database unchanged; this structure is only their rendering.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountConfirmationEmailParts {
    pub subject: Option<String>,
    pub from: Option<String>,
    /// The sender's bare address, without the display name `from` carries.
    pub from_address: Option<String>,
    pub to: Option<String>,
    pub date: Option<String>,
    pub body_text: String,
    pub body_html: Option<String>,
}
impl_pii_format!(AccountConfirmationEmailParts, subject, from, from_address, to, body_text, body_html; date);

fn one_address(address: &mail_parser::Addr<'_>) -> Option<String> {
    match (address.name.as_deref(), address.address.as_deref()) {
        (Some(name), Some(email)) if !name.trim().is_empty() && !email.trim().is_empty() => {
            Some(format!("{} <{}>", name.trim(), email.trim()))
        }
        (_, Some(email)) if !email.trim().is_empty() => Some(email.trim().to_owned()),
        (Some(name), _) if !name.trim().is_empty() => Some(name.trim().to_owned()),
        _ => None,
    }
}

fn sanitized_confirmation_html(raw_html: &str) -> String {
    ammonia::Builder::default()
        .rm_tags(["img"])
        .clean(raw_html)
        .to_string()
}

fn address_line(address: Option<&mail_parser::Address<'_>>) -> Option<String> {
    let addresses: Vec<String> = match address? {
        mail_parser::Address::List(list) => list.iter().filter_map(one_address).collect(),
        mail_parser::Address::Group(groups) => groups
            .iter()
            .flat_map(|group| group.addresses.iter())
            .filter_map(one_address)
            .collect(),
    };
    (!addresses.is_empty()).then(|| addresses.join(", "))
}

/// Parse the raw RFC 822 mail for display. HTML is sanitized here and again
/// where it is embedded; text is generated from the HTML only when the mail
/// carries no text part.
pub fn parse_account_confirmation_raw(raw: &[u8]) -> Result<AccountConfirmationEmailParts, String> {
    let parsed = mail_parser::MessageParser::default()
        .parse(raw)
        .ok_or_else(|| "The original email could not be read.".to_owned())?;
    let mut body_text = parsed
        .body_text(0)
        .map(|text| text.into_owned())
        .unwrap_or_default();
    let body_html = parsed
        .body_html(0)
        .map(|html| sanitized_confirmation_html(&html));
    if body_text.trim().is_empty()
        && let Some(html) = &body_html
    {
        body_text = html2text::from_read(html.as_bytes(), 80).unwrap_or_default();
    }
    Ok(AccountConfirmationEmailParts {
        subject: parsed.subject().map(str::to_owned),
        from: address_line(parsed.from()),
        from_address: parsed
            .from()
            .and_then(|from| from.first()?.address())
            .map(|address| address.trim().to_owned()),
        to: address_line(parsed.to()),
        date: parsed.date().map(|date| date.to_rfc3339()),
        body_text,
        body_html,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_mail_parses_headers_and_sanitizes_the_html_for_display() {
        let raw = concat!(
            "From: BIR <ebirforms-noreply@bir.gov.ph>\r\n",
            "To: filer@example.test\r\n",
            "Subject: Tax Return Receipt Confirmation\r\n",
            "Date: Fri, 18 Dec 2026 10:30:00 +0800\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<p onclick=\"bad()\">File name: x.xml</p><script>bad()</script><img src=\"https://tracker.example/pixel.png\">",
        )
        .as_bytes();
        let parts = parse_account_confirmation_raw(raw).unwrap();
        assert_eq!(
            parts.subject.as_deref(),
            Some("Tax Return Receipt Confirmation")
        );
        assert_eq!(
            parts.from.as_deref(),
            Some("BIR <ebirforms-noreply@bir.gov.ph>")
        );
        assert_eq!(
            parts.from_address.as_deref(),
            Some("ebirforms-noreply@bir.gov.ph")
        );
        assert_eq!(parts.to.as_deref(), Some("filer@example.test"));
        let html = parts.body_html.expect("html body");
        assert!(html.contains("File name"), "{html}");
        assert!(!html.contains("script"), "{html}");
        assert!(!html.contains("onclick"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("tracker.example"), "{html}");
        assert!(parts.body_text.contains("File name"), "{}", parts.body_text);
    }

    #[test]
    fn raw_mail_without_readable_headers_or_body_still_opens_empty() {
        let parts = parse_account_confirmation_raw(b"\x00\x01\x02").unwrap();
        assert_eq!(parts.subject, None);
        assert!(parts.body_text.is_empty());
        assert_eq!(parts.body_html, None);
    }
    use crate::db::ReceiptConfirmationOutcome;
    use crate::forms::FilingStatus;
    use crate::forms::form_1601c::Form1601CDraft;
    use crate::forms::queueable::QueueableForm;

    fn feed_item(
        id: &str,
        ticket: Option<&str>,
        bir_received_at: Option<i64>,
    ) -> bir_submit::BirConfirmation {
        bir_submit::BirConfirmation {
            id: id.into(),
            profile_id: "profile-row".into(),
            tin: "00000000000000".into(),
            file_name: None,
            form_type: Some("1601Cv2018".into()),
            period: Some("092026".into()),
            bir_received_at,
            received_at: bir_received_at.unwrap_or(1_800_000_000) + 30,
            stored_at: bir_received_at.unwrap_or(1_800_000_000) + 60,
            size_bytes: 100,
            ticket: ticket.map(str::to_owned),
            sent_through_share: false,
            access: bir_submit::MailAccess::Own,
            test: false,
            is_new: false,
        }
    }

    fn submit_relay_1601c(db: &Database, jti: &str) -> Form1601CDraft {
        submit_relay(db, crate::filing_queue::mandatory_lab_1601c_draft(), jti)
    }

    /// The return queued and claimed, as the worker has it while it sends.
    fn claimed_1601c(db: &Database, mut queued: Form1601CDraft) -> (Form1601CDraft, String) {
        use crate::db::Claim1601CSubmissionResult;

        let profile = crate::filing_queue::mandatory_lab_1601c_profile();
        db.save_profile(profile).unwrap();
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
        let Claim1601CSubmissionResult::Claimed { draft, token } = claim else {
            panic!("expected claim");
        };
        (draft, token)
    }

    fn submit_relay(db: &Database, queued: Form1601CDraft, jti: &str) -> Form1601CDraft {
        let (mut draft, token) = claimed_1601c(db, queued);
        draft.transition_to_submitted(draft.default_submission_filename(), false);
        draft.relay_ticket_jti = Some(jti.to_string());
        db.finish_claimed_1601c_submission(&draft, &token).unwrap();
        db.get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn the_feed_path_is_only_the_filenames_own_tin_root_at_buwiz() {
        assert!(feed_path_submission_filename(
            "12345678900000-1601Cv2018-092026#123456789@buwiz.com#.xml"
        ));
        assert!(feed_path_submission_filename(
            "12345678900000-1601Cv2018-092026#123456789@BUWIZ.COM#.xml"
        ));
        assert!(!feed_path_submission_filename(
            "12345678900000-1601Cv2018-092026#12345678900000@buwiz.com#.xml"
        ));
        assert!(!feed_path_submission_filename(
            "12345678900000-1601Cv2018-092026#person@example.test#.xml"
        ));
        assert!(!feed_path_submission_filename("not-a-submission.xml"));
    }

    #[test]
    fn an_exact_jti_confirms_and_records_the_account_server_receipt() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_relay_1601c(&db, "jti-exact");
        let unix = chrono::Utc::now().timestamp() + 120;
        let mut item = feed_item("confirmation-1", Some("jti-exact"), Some(unix));
        item.file_name = submitted.submission_filename.clone();
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.confirmed, 1);
        let confirmed = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
        let item = db
            .account_confirmation("server", "account", "confirmation-1")
            .unwrap()
            .unwrap();
        assert_eq!(item.match_state, "matched");
        let expected_key = format!("form_draft:{}", confirmed.id.unwrap());
        assert_eq!(
            item.matched_return_key.as_deref(),
            Some(expected_key.as_str())
        );
        let receipt_id = item.receipt_id.unwrap();
        assert_eq!(confirmed.receipt_id, Some(receipt_id));
        assert_eq!(
            db.submission_receipt_source(receipt_id).unwrap(),
            Some("account_server".to_string())
        );

        let second = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(second, ConfirmationMatchReport::default());
    }

    /// The app never saw the send end, and the person says that the BIR's email
    /// came. The confirmation finds the return whether it came before that
    /// answer or after it.
    #[test]
    fn a_return_that_a_person_marked_as_sent_is_confirmed_by_its_ticket() {
        for came_before in [true, false] {
            let db = Database::open_in_memory_for_tests().unwrap();
            let (draft, token) =
                claimed_1601c(&db, crate::filing_queue::mandatory_lab_1601c_draft());
            let (tin, year, month) = (draft.tin.as_str(), draft.taxable_year, draft.month);
            let note = serde_json::json!({
                "server": "https://account.example",
                "submission_id": "submission-1",
                "jti": "jti-unanswered",
                "xml_sha256": "",
                "opening": true,
                "noted_at": chrono::Utc::now(),
            })
            .to_string();
            for pending in [Some(note.as_str()), None] {
                assert!(
                    db.note_claimed_1601c_relay_pending(tin, year, month, &token, pending)
                        .unwrap()
                );
            }
            let bir_time = chrono::Utc::now().timestamp();
            let mut item = feed_item("confirmation-1", Some("jti-unanswered"), Some(bir_time));
            item.file_name = Some(draft.default_submission_filename());
            let arrives = || {
                db.insert_account_confirmation("server", "account", &item)
                    .unwrap();
            };
            if came_before {
                arrives();
                let report = match_account_confirmations(&db, "server", "account").unwrap();
                assert_eq!((report.confirmed, report.unmatched), (0, 1));
            }
            db.mark_claimed_1601c_received(tin, year, month).unwrap();
            if !came_before {
                arrives();
            }
            let report = match_account_confirmations(&db, "server", "account").unwrap();
            assert_eq!(report.confirmed, 1, "came before the answer: {came_before}");
            let kept = db.get_1601c_draft(tin, year, month).unwrap().unwrap();
            assert_eq!(kept.status, FilingStatus::Confirmed);
        }
    }

    /// relay-protocol.md 12.1: "`file_name` is the BIR's `File name:` line as
    /// it read". The BIR's own mail leaves out the `#address#` the return was
    /// filed under.
    #[test]
    fn the_file_name_line_of_the_birs_live_mail_confirms_the_send() {
        let line = crate::receipt::LIVE_1601C_RECEIPT_MAIL
            .lines()
            .find_map(|line| line.strip_prefix("File name:"))
            .unwrap()
            .trim();
        assert_eq!(line, "00000000000000-1601Cv2018-102026.xml");

        let db = Database::open_in_memory_for_tests().unwrap();
        let october = crate::filing_queue::mandatory_lab_1601c_october_2026_draft();
        let submitted = submit_relay(&db, october, "jti-live-mail");
        let filed_as = "00000000000000-1601Cv2018-102026#filer@example.com#.xml";
        assert_eq!(submitted.submission_filename.as_deref(), Some(filed_as));
        let unix = chrono::Utc::now().timestamp() + 120;
        let mut item = feed_item("live-mail", Some("jti-live-mail"), Some(unix));
        item.period = Some("102026".to_owned());
        item.file_name = Some(line.to_owned());
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.confirmed, 1);
        let confirmed = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
        assert_eq!(confirmed.submission_filename.as_deref(), Some(filed_as));
    }

    /// The server reads the BIR's line in any letter case, so the app does too.
    /// A line that carries an address has to be the whole name.
    #[test]
    fn a_bir_line_names_a_file_in_any_letter_case_and_never_another_address() {
        let filed_as = "12345678900000-1601Cv2018-102026#filer@example.com#.xml";
        for line in [
            "12345678900000-1601Cv2018-102026.xml",
            "12345678900000-1601CV2018-102026.XML",
            "12345678900000-1601Cv2018-102026",
            filed_as,
        ] {
            assert!(bir_line_names_file(line, filed_as), "{line}");
        }
        for line in [
            "12345678900001-1601Cv2018-102026.xml",
            "12345678900000-1601Cv2018-092026.xml",
            "12345678900000-1601Cv2018-102026#other@example.com#.xml",
            "",
        ] {
            assert!(!bir_line_names_file(line, filed_as), "{line}");
        }
    }

    #[test]
    fn a_null_file_name_does_not_match_even_with_the_exact_ticket() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_relay_1601c(&db, "jti-null-file");
        let unix = chrono::Utc::now().timestamp() + 120;
        let item = feed_item("confirmation-null-file", Some("jti-null-file"), Some(unix));
        assert_eq!(item.file_name, None);
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.unmatched, 1);
        assert_eq!(report.confirmed, 0);
        let item = db
            .account_confirmation("server", "account", "confirmation-null-file")
            .unwrap()
            .unwrap();
        assert_eq!(item.match_state, "unmatched");
        let draft = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Submitted);
        assert_eq!(account_receipt_rows(&db), 0);
    }

    #[test]
    fn a_failed_mark_rolls_the_confirmation_back() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_relay_1601c(&db, "jti-mark-fails");
        let unix = chrono::Utc::now().timestamp() + 120;
        let mut item = feed_item(
            "confirmation-mark-fails",
            Some("jti-mark-fails"),
            Some(unix),
        );
        item.file_name = submitted.submission_filename.clone();
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();
        db.conn
            .execute(
                "CREATE TRIGGER fail_account_confirmation_mark
                 BEFORE UPDATE ON account_confirmations
                 BEGIN SELECT RAISE(FAIL, 'injected mark failure'); END",
                [],
            )
            .unwrap();

        let error = match_account_confirmations(&db, "server", "account")
            .expect_err("the injected mark failure stops the match");
        assert!(
            error.to_string().contains("injected mark failure"),
            "{error}"
        );
        let draft = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Submitted);
        let item = db
            .account_confirmation("server", "account", "confirmation-mark-fails")
            .unwrap()
            .unwrap();
        assert_eq!(item.match_state, "pending");
        assert_eq!(account_receipt_rows(&db), 0);
    }

    #[test]
    fn a_matching_item_without_the_bir_time_is_shown_with_the_return_but_confirms_nothing() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let submitted = submit_relay_1601c(&db, "jti-no-time");
        let mut item = feed_item("confirmation-no-time", Some("jti-no-time"), None);
        item.file_name = submitted.submission_filename.clone();
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.missing_time, 1);
        let item = db
            .account_confirmation("server", "account", "confirmation-no-time")
            .unwrap()
            .unwrap();
        assert_eq!(item.match_state, "missing_time");
        let expected_key = format!("form_draft:{}", submitted.id.unwrap());
        assert_eq!(
            item.matched_return_key.as_deref(),
            Some(expected_key.as_str())
        );
        assert_eq!(item.receipt_id, None);
        let still_submitted = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(still_submitted.status, FilingStatus::Submitted);
    }

    #[test]
    fn an_exact_jti_confirms_a_queueable_form_too() {
        use crate::forms::queueable::QueueableForm;
        use crate::forms::queueable::test_support::TestForm;

        let db = Database::open_in_memory_for_tests().unwrap();
        let id = db.save_queueable_draft(&TestForm::new(6, 10.0)).unwrap();
        let mut form = TestForm::new(6, 10.0);
        form.id = Some(id);
        form.queue(crate::filing_queue::QueueAuthSource::Gui)
            .unwrap();
        let filename = form.submission_filename();
        form.lifecycle
            .transition_to_submitted(filename.clone(), false);
        form.lifecycle.relay_ticket_jti = Some("queue-jti".into());
        db.conn
            .execute(
                "UPDATE form_drafts SET status = 'Submitted', data_json = ?1 WHERE id = ?2",
                rusqlite::params![serde_json::to_string(&form).unwrap(), id],
            )
            .unwrap();
        let unix = chrono::Utc::now().timestamp() + 60;
        let mut item = feed_item("cq", Some("queue-jti"), Some(unix));
        item.tin = form.tin.replace('-', "");
        item.file_name = Some(filename);
        item.form_type = Some(TestForm::TYPE.into());
        item.period = Some("062025".into());
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.confirmed, 1);
        let stored = db
            .get_queueable_draft::<TestForm>(&form.tin, form.taxable_year, i64::from(form.month))
            .unwrap()
            .unwrap();
        assert_eq!(stored.lifecycle.status, FilingStatus::Confirmed);
        let receipt_id = stored.lifecycle.receipt_id.unwrap();
        assert_eq!(
            db.submission_receipt_source(receipt_id).unwrap().as_deref(),
            Some("account_server")
        );
    }

    fn account_receipt_rows(db: &Database) -> i64 {
        db.conn
            .query_row(
                "SELECT COUNT(*) FROM submission_receipts WHERE receipt_source = 'account_server'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn original_and_amendment_items_confirm_their_own_returns_with_one_filename() {
        use crate::forms::queueable::test_support::TestForm;

        let db = Database::open_in_memory_for_tests().unwrap();
        let filename = "12345678800000-TESTQv1-06152025#sample@example.com#.xml";
        let bir_name = "12345678800000-TESTQv1-06152025.xml";
        let mut ids = Vec::new();
        for jti in ["original-jti", "amendment-jti"] {
            let mut form = TestForm::new(6, 10.0);
            form.tin = "12345678800000".to_owned();
            form.compute();
            form.lifecycle.status = FilingStatus::Queued;
            form.lifecycle
                .transition_to_submitted(filename.to_owned(), false);
            form.lifecycle.relay_ticket_jti = Some(jti.to_owned());
            db.conn
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                     VALUES (?1, 'TESTQ', 2025, NULL, '2025-06', 'Submitted', ?2)",
                    rusqlite::params![form.tin, serde_json::to_string(&form).unwrap()],
                )
                .unwrap();
            ids.push(db.conn.last_insert_rowid());
        }

        let now = chrono::Utc::now().timestamp() + 300;
        for (id, ticket, unix) in [
            ("original-item", "original-jti", now),
            ("amendment-item", "amendment-jti", now + 10),
        ] {
            let mut item = feed_item(id, Some(ticket), Some(unix));
            item.tin = "123-456-788-00000".to_owned();
            item.file_name = Some(bir_name.to_owned());
            item.form_type = Some("TESTQv1".to_owned());
            item.period = Some("06152025".to_owned());
            db.insert_account_confirmation("server", "account", &item)
                .unwrap();
        }

        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.confirmed, 2, "the newer amendment is matched first");
        assert_eq!(report.unmatched, 0);
        for (row_id, item_id) in ids.iter().zip(["original-item", "amendment-item"]) {
            let status: String = db
                .conn
                .query_row(
                    "SELECT json_extract(data_json, '$.status') FROM form_drafts WHERE id = ?1",
                    rusqlite::params![row_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(status, "Confirmed");
            let item = db
                .account_confirmation("server", "account", item_id)
                .unwrap()
                .unwrap();
            assert_eq!(item.match_state, "matched");
            assert_eq!(
                item.matched_return_key.as_deref(),
                Some(format!("form_draft:{row_id}").as_str())
            );
        }
        assert_eq!(account_receipt_rows(&db), 2);
    }

    /// The three kinds of stored return.
    #[derive(Debug, Clone, Copy)]
    enum Kind {
        Monthly1601C,
        Quarterly2551Q,
        Generic,
    }

    const KINDS: [Kind; 3] = [Kind::Monthly1601C, Kind::Quarterly2551Q, Kind::Generic];

    fn new_2551q() -> crate::forms::form_2551q::Form2551QDraft {
        use crate::forms::form_2551q::{Form2551QDraft, Item13Election};
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.business_start_date = chrono::NaiveDate::from_ymd_opt(2020, 1, 1);
        let mut draft = Form2551QDraft::new_from_effective_profile(&profile, 2026, 1);
        draft.item_13_election = Item13Election::Graduated;
        draft
    }

    impl Kind {
        /// Send this kind's return with a ticket: a new one the first time, and
        /// the stored Draft after that. Its row and its file name.
        fn send(self, db: &Database, ticket: &str) -> (i64, String) {
            use crate::forms::queueable::test_support::TestForm;
            let (id, filename, json) = match self {
                Self::Monthly1601C => {
                    let new = crate::filing_queue::mandatory_lab_1601c_draft();
                    let stored = db.get_1601c_draft(&new.tin, new.taxable_year, new.month);
                    let mut draft = stored.unwrap().unwrap_or(new);
                    let id = db.save_1601c_draft(&draft).unwrap();
                    draft.transition_to_queued().unwrap();
                    let filename = draft.default_submission_filename();
                    draft.transition_to_submitted(filename.clone(), false);
                    draft.relay_ticket_jti = Some(ticket.to_owned());
                    (id, filename, serde_json::to_string(&draft))
                }
                Self::Quarterly2551Q => {
                    let new = new_2551q();
                    let stored = db.get_2551q_draft(&new.tin, new.taxable_year, new.quarter);
                    let mut draft = stored.unwrap().unwrap_or(new);
                    let id = db.save_2551q_draft(&draft).unwrap();
                    draft.transition_to_queued().unwrap();
                    let filename = draft.default_submission_filename();
                    draft.transition_to_submitted(filename.clone(), false);
                    draft.relay_ticket_jti = Some(ticket.to_owned());
                    (id, filename, serde_json::to_string(&draft))
                }
                Self::Generic => {
                    let new = TestForm::new(6, 10.0);
                    let stored = db.get_queueable_draft(&new.tin, new.taxable_year, 6);
                    let mut form: TestForm = stored.unwrap().unwrap_or(new);
                    let id = db.save_queueable_draft(&form).unwrap();
                    form.queue(crate::filing_queue::QueueAuthSource::Gui)
                        .unwrap();
                    let filename = form.submission_filename();
                    form.lifecycle
                        .transition_to_submitted(filename.clone(), false);
                    form.lifecycle.relay_ticket_jti = Some(ticket.to_owned());
                    (id, filename, serde_json::to_string(&form))
                }
            };
            db.conn
                .execute(
                    "UPDATE form_drafts SET status = 'Submitted', data_json = ?1 WHERE id = ?2",
                    rusqlite::params![json.unwrap(), id],
                )
                .unwrap();
            (id, filename)
        }

        /// The person amends it: the original as it is kept.
        fn amend(self, db: &Database) -> crate::db::AmendmentSnapshot {
            use crate::forms::queueable::test_support::TestForm;
            let kept = match self {
                Self::Monthly1601C => {
                    let new = crate::filing_queue::mandatory_lab_1601c_draft();
                    db.revert_1601c_for_amendment(&new.tin, new.taxable_year, new.month)
                        .map(|reverted| reverted.snapshot_id)
                }
                Self::Quarterly2551Q => {
                    let new = new_2551q();
                    db.revert_2551q_for_amendment(&new.tin, new.taxable_year, new.quarter)
                        .map(|reverted| reverted.snapshot_id)
                }
                Self::Generic => {
                    let new = TestForm::new(6, 10.0);
                    db.revert_queueable_for_amendment::<TestForm>(&new.tin, new.taxable_year, 6)
                        .map(|reverted| reverted.snapshot_id)
                }
            };
            let id = kept.unwrap().expect("the original is kept");
            db.get_amendment_snapshot(id).unwrap().unwrap()
        }
    }

    /// The feed's item for the return with this file name.
    fn item_of(
        filename: &str,
        ticket: &str,
        bir_received_at: Option<i64>,
    ) -> bir_submit::BirConfirmation {
        let name = bir_submit::client::FileName::parse(filename).unwrap();
        bir_submit::BirConfirmation {
            tin: name.tin,
            file_name: Some(filename.to_owned()),
            form_type: Some(name.form),
            period: Some(name.period),
            ..feed_item(&format!("item-{ticket}"), Some(ticket), bir_received_at)
        }
    }

    fn row_of(db: &Database, id: i64) -> (String, String) {
        db.conn
            .query_row(
                "SELECT status, data_json FROM form_drafts WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn kept_item(db: &Database, ticket: &str) -> crate::db::AccountConfirmation {
        db.account_confirmation("server", "account", &format!("item-{ticket}"))
            .unwrap()
            .unwrap()
    }

    /// The return was amended before the BIR's confirmation of the original
    /// came. That confirmation belongs to the kept original, with or without
    /// the BIR's time: the amendment is still a Draft, and nothing else changes.
    #[test]
    fn an_original_amended_before_its_confirmation_keeps_that_confirmation() {
        let now = chrono::Utc::now().timestamp();
        for kind in KINDS {
            for bir_time in [Some(now + 300), None] {
                let db = Database::open_in_memory_for_tests().unwrap();
                let (id, filename) = kind.send(&db, "original");
                let kept = kind.amend(&db);
                let amendment = row_of(&db, id);
                assert_eq!(amendment.0, "Draft", "{kind:?}");
                db.insert_account_confirmation(
                    "server",
                    "account",
                    &item_of(&filename, "original", bir_time),
                )
                .unwrap();

                let report = match_account_confirmations(&db, "server", "account").unwrap();
                assert_eq!(
                    (report.amended_original, report.confirmed, report.unmatched),
                    (1, 0, 0),
                    "{kind:?}"
                );
                let item = kept_item(&db, "original");
                assert_eq!(item.match_state, "matched", "{kind:?}");
                assert_eq!(
                    item.matched_return_key,
                    Some(format!("amendment_snapshot:{}", kept.id)),
                    "{kind:?}"
                );
                assert_eq!(item.receipt_id, None, "{kind:?}");
                assert_eq!(account_receipt_rows(&db), 0, "{kind:?}");
                assert_eq!(row_of(&db, id), amendment, "{kind:?}: the amendment");
                assert!(
                    db.get_amendment_snapshot(kept.id).unwrap().as_ref() == Some(&kept),
                    "{kind:?}: the kept original"
                );
                let none = db.list_unmatched_account_confirmations("server", "account");
                assert!(none.unwrap().is_empty(), "{kind:?}");

                let found = |account: &str| {
                    db.account_confirmation_for_original("server", account, &kept)
                        .unwrap()
                        .map(|found| found.id)
                };
                assert_eq!(found("account"), Some(item.id), "{kind:?}");
                assert_eq!(found("another account"), None, "{kind:?}");
            }
        }
    }

    /// Both returns have one file name. Each confirmation goes to its own by
    /// the ticket, whichever comes first.
    #[test]
    fn an_original_and_its_amendment_each_get_their_own_confirmation() {
        let now = chrono::Utc::now().timestamp();
        for kind in KINDS {
            for order in [["original", "amendment"], ["amendment", "original"]] {
                let db = Database::open_in_memory_for_tests().unwrap();
                let (id, filename) = kind.send(&db, "original");
                let kept = kind.amend(&db);
                let (again, same_name) = kind.send(&db, "amendment");
                assert_eq!((again, &same_name), (id, &filename), "{kind:?}");

                for ticket in order {
                    let before = row_of(&db, id);
                    let item = item_of(&filename, ticket, Some(now + 300));
                    db.insert_account_confirmation("server", "account", &item)
                        .unwrap();
                    let report = match_account_confirmations(&db, "server", "account").unwrap();
                    let its_own = ticket == "amendment";
                    assert_eq!(
                        (report.confirmed, report.amended_original),
                        (usize::from(its_own), usize::from(!its_own)),
                        "{kind:?} {order:?} {ticket}"
                    );
                    assert_eq!(
                        row_of(&db, id) == before,
                        !its_own,
                        "{kind:?} {order:?}: only its own confirmation changes the return"
                    );
                }
                assert_eq!(row_of(&db, id).0, "Confirmed", "{kind:?} {order:?}");
                assert_eq!(
                    kept_item(&db, "original").matched_return_key,
                    Some(format!("amendment_snapshot:{}", kept.id))
                );
                assert_eq!(
                    kept_item(&db, "amendment").matched_return_key,
                    Some(format!("form_draft:{id}"))
                );
                assert_eq!(account_receipt_rows(&db), 1, "{kind:?} {order:?}");
            }
        }
    }

    /// The confirmation came before the return was amended: the original's
    /// view finds it by its receipt.
    #[test]
    fn a_confirmed_original_keeps_its_confirmation_when_it_is_amended() {
        for kind in KINDS {
            let db = Database::open_in_memory_for_tests().unwrap();
            let (_, filename) = kind.send(&db, "original");
            let now = chrono::Utc::now().timestamp();
            let item = item_of(&filename, "original", Some(now + 300));
            db.insert_account_confirmation("server", "account", &item)
                .unwrap();
            let report = match_account_confirmations(&db, "server", "account").unwrap();
            assert_eq!(report.confirmed, 1, "{kind:?}");

            let kept = kind.amend(&db);
            assert_eq!(kept.status_at_revert, "Confirmed", "{kind:?}");
            let found = db
                .account_confirmation_for_original("server", "account", &kept)
                .unwrap();
            assert_eq!(found, Some(kept_item(&db, "original")), "{kind:?}");
        }
    }

    #[test]
    fn a_kept_original_takes_no_confirmation_with_other_details() {
        let now = chrono::Utc::now().timestamp();
        for other in ["tin", "form", "period", "file_name", "ticket"] {
            let db = Database::open_in_memory_for_tests().unwrap();
            let (_, filename) = Kind::Monthly1601C.send(&db, "original");
            let kept = Kind::Monthly1601C.amend(&db);
            let mut item = item_of(&filename, "original", Some(now + 300));
            match other {
                "tin" => item.tin = "123-456-780-00000".to_owned(),
                "form" => item.form_type = Some("1601EQv2018".to_owned()),
                "period" => item.period = Some("082026".to_owned()),
                "file_name" => {
                    item.file_name = Some("00000000000000-1601Cv2018-082026.xml".to_owned());
                }
                _ => item.ticket = Some("another".to_owned()),
            }
            db.insert_account_confirmation("server", "account", &item)
                .unwrap();
            let report = match_account_confirmations(&db, "server", "account").unwrap();
            assert_eq!(
                (report.unmatched, report.amended_original),
                (1, 0),
                "{other}"
            );
            assert_eq!(
                kept_item(&db, "original").match_state,
                "unmatched",
                "{other}"
            );
            let found = db.account_confirmation_for_original("server", "account", &kept);
            assert_eq!(found.unwrap(), None, "{other}");
        }
    }

    /// An original from before the ticket was written on its own.
    #[test]
    fn a_kept_original_with_only_a_receipt_is_found_by_the_receipts_ticket() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let (id, filename) = Kind::Monthly1601C.send(&db, "original");
        let payload = data_encoding::BASE64URL_NOPAD.encode(br#"{"jti":"original"}"#);
        db.conn
            .execute(
                "UPDATE form_drafts SET data_json = json_set(
                     json_remove(data_json, '$.relay_ticket_jti'), '$.relay_receipt', ?1)
                 WHERE id = ?2",
                rusqlite::params![format!("header.{payload}.signature"), id],
            )
            .unwrap();
        Kind::Monthly1601C.amend(&db);
        let item = item_of(&filename, "original", Some(chrono::Utc::now().timestamp()));
        db.insert_account_confirmation("server", "account", &item)
            .unwrap();
        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.amended_original, 1);
    }

    #[test]
    fn an_item_whose_metadata_disagrees_with_the_ticketed_draft_stays_unmatched() {
        for mutate in ["tin", "form", "period", "file_name", "file_address"] {
            let db = Database::open_in_memory_for_tests().unwrap();
            let submitted = submit_relay_1601c(&db, "metadata-jti");
            let unix = chrono::Utc::now().timestamp() + 120;
            let mut item = feed_item("metadata-mismatch", Some("metadata-jti"), Some(unix));
            item.file_name = submitted.submission_filename.clone();
            match mutate {
                "tin" => item.tin = "123-456-780-00000".to_owned(),
                "form" => item.form_type = Some("1601EQv2018".to_owned()),
                "period" => item.period = Some("082026".to_owned()),
                "file_name" => {
                    item.file_name = Some("00000000000000-1601Cv2018-082026.xml".to_owned())
                }
                "file_address" => {
                    item.file_name =
                        Some("00000000000000-1601Cv2018-092026#other@example.test#.xml".to_owned())
                }
                _ => unreachable!(),
            }
            db.insert_account_confirmation("server", "account", &item)
                .unwrap();

            let report = match_account_confirmations(&db, "server", "account").unwrap();
            assert_eq!(report.unmatched, 1, "{mutate}");
            assert_eq!(report.confirmed, 0, "{mutate}");
            let item = db
                .account_confirmation("server", "account", "metadata-mismatch")
                .unwrap()
                .unwrap();
            assert_eq!(item.match_state, "unmatched", "{mutate}");
            let draft = db
                .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
                .unwrap()
                .unwrap();
            assert_eq!(draft.status, FilingStatus::Submitted, "{mutate}");
            assert_eq!(account_receipt_rows(&db), 0, "{mutate}");
        }
    }

    #[test]
    fn another_ticket_or_a_dry_run_confirms_nothing() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut submitted = submit_relay_1601c(&db, "jti-real");
        let named_item = |id, ticket, seconds| {
            let unix = chrono::Utc::now().timestamp() + seconds;
            let mut item = feed_item(id, Some(ticket), Some(unix));
            item.file_name = Some("00000000000000-1601Cv2018-092026.xml".to_owned());
            item
        };
        db.insert_account_confirmation(
            "server",
            "account",
            &named_item("wrong-ticket", "jti-other", 120),
        )
        .unwrap();
        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(report.unmatched, 1);

        submitted.submitted_dry_run = true;
        let json = serde_json::to_string(&submitted).unwrap();
        db.conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
                rusqlite::params![json, submitted.id],
            )
            .unwrap();
        db.insert_account_confirmation(
            "server",
            "account",
            &named_item("dry-run-ticket", "jti-real", 180),
        )
        .unwrap();
        let report = match_account_confirmations(&db, "server", "account").unwrap();
        assert_eq!(
            report.unmatched, 2,
            "the earlier wrong ticket is retried, as a send may commit after its feed item"
        );
        let still_submitted = db
            .get_1601c_draft(&submitted.tin, submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(still_submitted.status, FilingStatus::Submitted);
        assert_eq!(
            account_receipt_rows(&db),
            0,
            "a refused confirmation leaves no account-server receipt row"
        );
    }

    #[test]
    fn an_older_row_matches_through_its_stored_verified_receipt_payload() {
        let payload = data_encoding::BASE64URL_NOPAD.encode(br#"{"jti":"legacy-jti"}"#);
        let db = Database::open_in_memory_for_tests().unwrap();
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES ('12345678900000', '1601C', 2026, 9, NULL, 'Submitted', ?1)",
                rusqlite::params![serde_json::json!({
                    "relay_receipt": format!("header.{payload}.signature"),
                    "submitted_dry_run": false,
                    "submission_filename": "12345678900000-1601Cv2018-092026#person@example.test#.xml"
                }).to_string()],
            )
            .unwrap();
        let drafts = db.submitted_relay_drafts().unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].relay_ticket_jti, "legacy-jti");
    }

    #[test]
    fn the_account_receipt_path_does_not_use_mailbox_authentication() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let draft = submit_relay_1601c(&db, "ticket-1");
        let receipt = crate::receipt::BirReceiptConfirmation {
            filename: draft
                .submission_filename
                .clone()
                .expect("submitted filename"),
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 13, 0).unwrap(),
            source_from: None,
            raw_text: String::new(),
            raw_html: None,
        };
        let (stored, _) = db
            .save_account_server_receipt("server", "account", "c1", &receipt, None)
            .unwrap();
        assert_eq!(
            db.confirm_account_server_submission_from_receipt(
                &stored,
                draft.id.expect("submitted draft id")
            )
            .unwrap(),
            ReceiptConfirmationOutcome::Confirmed,
            "the account-server path needs no mailbox row or verdict before the matcher runs"
        );
    }
    #[test]
    fn feed_path_returns_leave_the_mailbox_scan_and_enter_the_feed_scan() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let now = chrono::Utc::now();
        let sent = now.to_rfc3339();
        for (form_code, filename) in [
            (
                "1601C",
                "12345678900000-1601Cv2018-092026#123456789@buwiz.com#.xml",
            ),
            (
                "2551Q",
                "12345678900000-2551Qv2018-032026#person@example.test#.xml",
            ),
        ] {
            db.conn
                .execute(
                    "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                     VALUES ('12345678900000', ?1, 2026, 3, NULL, 'Submitted', ?2)",
                    rusqlite::params![
                        form_code,
                        serde_json::json!({
                            "submission_filename": filename,
                            "submitted_at": sent,
                            "submitted_dry_run": false,
                            // A send whose filename names the person's own
                            // address still belongs in the mailbox scan: the BIR
                            // mails that address no matter which transport carried
                            // the return. submitted_via_relay itself is the local
                            // mock relay, which never reaches the BIR.
                            "submitted_via_relay": false
                        })
                        .to_string()
                    ],
                )
                .unwrap();
        }

        let email_waiting = db
            .returns_awaiting_bir_email("12345678900000", now)
            .unwrap();
        assert_eq!(email_waiting.len(), 1);
        assert_eq!(email_waiting[0].form_code, "2551Q");
        let feed_waiting = db.returns_awaiting_account_confirmation(now).unwrap();
        assert_eq!(feed_waiting.len(), 1);
        assert_eq!(feed_waiting[0].form_code, "1601C");
        assert!(
            !db.has_return_past_bir_email_window("12345678900000", now)
                .unwrap()
        );

        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES ('12345678900000', '1601C', 2026, 10, NULL, 'Submitted', ?1)",
                rusqlite::params![serde_json::json!({
                    "submission_filename": "12345678900000-1601Cv2018-102026#123456789@buwiz.com#.xml",
                    "submitted_at": sent,
                    "submitted_dry_run": false,
                    "submitted_via_relay": true
                })
                .to_string()],
            )
            .unwrap();
        let feed_waiting = db.returns_awaiting_account_confirmation(now).unwrap();
        assert_eq!(
            feed_waiting.len(),
            1,
            "the local mock relay send never reaches the BIR, so it does not poll the account feed"
        );
    }
}
