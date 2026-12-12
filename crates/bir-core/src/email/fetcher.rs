//! Shared IMAP fetch + parse pipeline.
//!
//! Both App Password and Google OAuth2 authenticate, then hand off to this
//! module for the actual search → fetch → parse → confirm workflow.

use crate::db::{Database, SubmissionReceipt};
use crate::lock_timing;
use crate::profile::{EmailAuthMethod, TaxpayerProfile, inbox_emails_match};
use crate::receipt::parse_bir_receipt_email;

use super::auth_oauth::{GOOGLE_NOT_IN_THIS_VERSION, GoogleOAuthAuth, google_sign_in_available};
use super::auth_password::AppPasswordAuth;
use super::inbox::{plan_email_poll_for_address, resolve_inbox_fetch_profiles};

/// How long one read or write on the IMAP connection may wait. A stalled server ends the poll with an error
/// instead of holding the poll (and the database handle it was given) for ever.
const IMAP_IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The one failure family a mailbox probe names. The details stay in logs; the person's answer
/// is one of these four phrases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProbeFailureKind {
    ServerNotReached,
    SecureConnectionFailed,
    LoginRefused,
    NotMailServer,
}

impl MailProbeFailureKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::ServerNotReached => "could not reach the mail server, try again",
            Self::SecureConnectionFailed => "secure connection failed",
            Self::LoginRefused => "login refused",
            Self::NotMailServer => "not a mail server",
        }
    }
}

/// A probe failure tagged at the step that produced it.
#[derive(Debug)]
pub struct MailProbeError {
    kind: MailProbeFailureKind,
    detail: String,
}

impl MailProbeError {
    pub fn new(kind: MailProbeFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub fn kind(&self) -> MailProbeFailureKind {
        self.kind
    }
}

impl std::fmt::Display for MailProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.detail)
    }
}

impl std::error::Error for MailProbeError {}

fn probe_error(kind: MailProbeFailureKind, detail: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(MailProbeError::new(kind, detail))
}

fn imap_port(profile: &TaxpayerProfile) -> u16 {
    match profile.email_auth_method {
        EmailAuthMethod::AppPassword => profile.imap_port.unwrap_or(993),
        EmailAuthMethod::GoogleOAuth => 993,
    }
}

/// The TCP connection to an IMAP server, with [`IMAP_IO_TIMEOUT`] on connect, reads and writes, before TLS.
fn imap_tcp_stream(host: &str, port: u16) -> Result<std::net::TcpStream, anyhow::Error> {
    use std::net::ToSocketAddrs;
    let mut last = None;
    for address in (host, port).to_socket_addrs()? {
        match std::net::TcpStream::connect_timeout(&address, IMAP_IO_TIMEOUT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(IMAP_IO_TIMEOUT))?;
                stream.set_write_timeout(Some(IMAP_IO_TIMEOUT))?;
                return Ok(stream);
            }
            Err(error) => last = Some(error),
        }
    }
    Err(match last {
        Some(error) => error.into(),
        None => anyhow::anyhow!("{host} has no address"),
    })
}

/// What `imap::connect` does (TCP, TLS, the greeting), on a stream with timeouts.
fn imap_connect(
    host: &str,
    port: u16,
    tls: &native_tls::TlsConnector,
) -> Result<imap::Client<native_tls::TlsStream<std::net::TcpStream>>, anyhow::Error> {
    let stream = imap_tcp_stream(host, port).map_err(|error| {
        probe_error(
            MailProbeFailureKind::ServerNotReached,
            format!("{host}:{port} did not answer ({error})"),
        )
    })?;
    let tls_stream = tls.connect(host, stream).map_err(|error| {
        probe_error(
            MailProbeFailureKind::SecureConnectionFailed,
            format!("TLS to {host}:{port} did not complete ({error})"),
        )
    })?;
    let mut client = imap::Client::new(tls_stream);
    client.read_greeting().map_err(|error| {
        probe_error(
            MailProbeFailureKind::NotMailServer,
            format!("{host}:{port} did not answer as IMAP ({error})"),
        )
    })?;
    Ok(client)
}

/// Trait that both auth backends implement.
pub trait ImapAuthenticator {
    fn authenticate(
        &self,
        client: imap::Client<native_tls::TlsStream<std::net::TcpStream>>,
    ) -> Result<
        (
            imap::Session<native_tls::TlsStream<std::net::TcpStream>>,
            Option<String>,
        ),
        anyhow::Error,
    >;

    /// The IMAP server hostname to connect to.
    fn host(&self) -> &str;
}

/// Fetch and process BIR confirmation emails for the given profile.
///
/// Automatically selects the correct auth strategy based on `email_auth_method`.
/// When several profiles share the inbox, Google OAuth credentials come from
/// the inbox-keyed grant (or a sibling with a refresh token), not list order.
pub fn fetch_and_process_emails(
    profile: &TaxpayerProfile,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
) -> Result<Vec<SubmissionReceipt>, anyhow::Error> {
    let since = window_since(chrono::Utc::now());
    fetch_and_process_emails_until(profile, db, &|| false, since)
}

/// The IMAP `SINCE` day of the background poll: the window, plus one day. `SINCE` compares a whole date with each
/// message's internal date in the server's own timezone, while the window is an exact instant; one more day keeps the
/// first hours of the boundary day (extra matches are harmless: receipts de-duplicate by file name).
fn window_since(now: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDate {
    now.date_naive() - chrono::Duration::days(super::BIR_EMAIL_WINDOW_DAYS + 1)
}

/// How far back an explicit check ("Check now") searches at most: a year.
const EXPLICIT_REACH_DAYS: i64 = 365;

/// Whether to search `email_address` now and from which day, or `None` when nothing is to be looked for.
/// The background poll (`explicit` false) searches only while a return waits within the window, from
/// [`window_since`]. An explicit check also searches for a return past the window (its BIR email may have come late),
/// back to the day before its oldest unconfirmed send, at most [`EXPLICIT_REACH_DAYS`] ago.
fn search_since(
    db: &Database,
    email_address: &str,
    now: chrono::DateTime<chrono::Utc>,
    explicit: bool,
) -> Option<chrono::NaiveDate> {
    let plan = plan_email_poll_for_address(db, email_address, now);
    let window = window_since(now);
    if !explicit {
        return plan.still_pending.then_some(window);
    }
    if !plan.still_pending && !plan.past_window {
        return None;
    }
    let floor = now.date_naive() - chrono::Duration::days(EXPLICIT_REACH_DAYS);
    let oldest = plan
        .matching_tins
        .iter()
        .filter_map(|tin| db.oldest_unconfirmed_send_date(tin, floor).ok().flatten())
        .min();
    Some(match oldest {
        Some(day) => (day - chrono::Duration::days(1)).max(floor).min(window),
        None => window,
    })
}

/// [`fetch_and_process_emails`] that stops between messages once `stop` says so.
fn fetch_and_process_emails_until(
    profile: &TaxpayerProfile,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    stop: &dyn Fn() -> bool,
    since: chrono::NaiveDate,
) -> Result<Vec<SubmissionReceipt>, anyhow::Error> {
    if !profile.is_email_tracking_active() {
        return Ok(vec![]);
    }

    let fetch_profiles = shared_inbox_fetch_profiles(profile, &db);
    fetch_with_resolved_profiles(&fetch_profiles, db, stop, since)
}

fn shared_inbox_fetch_profiles(
    profile: &TaxpayerProfile,
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
) -> Vec<TaxpayerProfile> {
    let Ok(db_guard) = lock_timing::lock(db) else {
        return Vec::new();
    };
    resolve_inbox_fetch_profiles(&db_guard, profile.inbox_email()).unwrap_or_default()
}

/// Try the shared inbox's credentials in order. Login refusal moves to the next stored app
/// password; the first credential that logs in performs the whole check. Any other failure is
/// a server or mail-path failure, not a reason to try another password.
fn fetch_with_resolved_profiles(
    profiles: &[TaxpayerProfile],
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    stop: &dyn Fn() -> bool,
    since: chrono::NaiveDate,
) -> Result<Vec<SubmissionReceipt>, anyhow::Error> {
    super::masked_external_result((|| {
        let mut last_login_refusal = None;
        for (index, profile) in profiles.iter().enumerate() {
            if stop() {
                return Err(anyhow::anyhow!("email polling stopped"));
            }
            match fetch_with_resolved_profile_inner(profile, db.clone(), stop, since) {
                Ok(receipts) => return Ok(receipts),
                Err(error)
                    if index + 1 < profiles.len()
                        && error.downcast_ref::<MailProbeError>().is_some_and(|probe| {
                            probe.kind() == MailProbeFailureKind::LoginRefused
                        }) =>
                {
                    last_login_refusal = Some(error);
                }
                Err(error) => return Err(error),
            }
        }
        Err(last_login_refusal.unwrap_or_else(|| anyhow::anyhow!("no inbox credential")))
    })())
}

fn fetch_with_resolved_profile_inner(
    profile: &TaxpayerProfile,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    stop: &dyn Fn() -> bool,
    since: chrono::NaiveDate,
) -> Result<Vec<SubmissionReceipt>, anyhow::Error> {
    let email = profile.inbox_email();

    // Build the right authenticator
    let (authenticator, host): (Box<dyn ImapAuthenticator>, String) =
        match profile.email_auth_method {
            EmailAuthMethod::AppPassword => {
                let host = profile
                    .imap_host
                    .as_deref()
                    .unwrap_or("imap.gmail.com")
                    .to_string();
                let auth =
                    AppPasswordAuth::new(email, profile.imap_app_password.as_deref().unwrap_or(""))
                        .map_err(|error| {
                            probe_error(
                                MailProbeFailureKind::LoginRefused,
                                format!("type an app password ({error})"),
                            )
                        })?;
                (Box::new(auth), host)
            }
            EmailAuthMethod::GoogleOAuth => {
                let access = profile.oauth_access_token.as_deref().unwrap_or("");
                let refresh = profile.oauth_refresh_token.as_deref().unwrap_or("");
                let auth = GoogleOAuthAuth::new(email, access, refresh).map_err(|error| {
                    probe_error(
                        MailProbeFailureKind::LoginRefused,
                        format!("reconnect the Google account ({error})"),
                    )
                })?;
                let host = "imap.gmail.com".to_string();
                (Box::new(auth), host)
            }
        };

    fetch_with_auth(authenticator.as_ref(), &host, db, profile, stop, since)
}

/// Test that a connection can be established and authenticated.
/// Returns `Ok(())` on success or an error describing the failure.
pub fn test_connection(profile: &TaxpayerProfile) -> Result<Option<String>, anyhow::Error> {
    test_connection_inner(profile).map_err(masked_probe_error)
}

fn masked_probe_error(error: anyhow::Error) -> anyhow::Error {
    if let Some(probe) = error.downcast_ref::<MailProbeError>() {
        return probe_error(
            probe.kind(),
            crate::logging::redact_external_text_for_log(&probe.detail),
        );
    }
    super::masked_external_error(error)
}

fn test_connection_inner(profile: &TaxpayerProfile) -> Result<Option<String>, anyhow::Error> {
    let tls = native_tls::TlsConnector::builder().build()?;
    test_connection_with_connector(profile, &tls)
}

fn test_connection_with_connector(
    profile: &TaxpayerProfile,
    tls: &native_tls::TlsConnector,
) -> Result<Option<String>, anyhow::Error> {
    let email = profile.inbox_email();
    let (authenticator, host): (Box<dyn ImapAuthenticator>, String) =
        match profile.email_auth_method {
            EmailAuthMethod::AppPassword => {
                let host = profile
                    .imap_host
                    .as_deref()
                    .unwrap_or("imap.gmail.com")
                    .to_string();
                let auth =
                    AppPasswordAuth::new(email, profile.imap_app_password.as_deref().unwrap_or(""))
                        .map_err(|error| {
                            probe_error(
                                MailProbeFailureKind::LoginRefused,
                                format!("type an app password ({error})"),
                            )
                        })?;
                (Box::new(auth), host)
            }
            EmailAuthMethod::GoogleOAuth => {
                let access = profile.oauth_access_token.as_deref().unwrap_or("");
                let refresh = profile.oauth_refresh_token.as_deref().unwrap_or("");
                let auth = GoogleOAuthAuth::new(email, access, refresh).map_err(|error| {
                    probe_error(
                        MailProbeFailureKind::LoginRefused,
                        format!("reconnect the Google account ({error})"),
                    )
                })?;
                (Box::new(auth), "imap.gmail.com".to_string())
            }
        };
    let client = imap_connect(&host, imap_port(profile), tls)?;
    let (mut session, new_access_token) = authenticator.authenticate(client).map_err(|error| {
        if error
            .downcast_ref::<imap::Error>()
            .is_some_and(|imap_error| {
                matches!(imap_error, imap::Error::No(_) | imap::Error::Bad(_))
            })
        {
            probe_error(
                MailProbeFailureKind::LoginRefused,
                format!("the mailbox refused the user name or app password ({error})"),
            )
        } else {
            probe_error(
                MailProbeFailureKind::ServerNotReached,
                format!("could not reach the mail server, try again ({error})"),
            )
        }
    })?;
    session.examine("INBOX").map_err(|error| {
        probe_error(
            MailProbeFailureKind::NotMailServer,
            format!("the server did not open an IMAP inbox ({error})"),
        )
    })?;
    session.logout().map_err(|error| {
        probe_error(
            MailProbeFailureKind::NotMailServer,
            format!("the server did not finish the read-only check ({error})"),
        )
    })?;
    Ok(new_access_token)
}

// ── Private ──────────────────────────────────────────────────────────────────

const UNSEEN_SAFE_FETCH_ITEM: &str = "BODY.PEEK[]";
const SENDER_HEADER_FETCH_ITEM: &str = "BODY.PEEK[HEADER.FIELDS (FROM MESSAGE-ID)]";
const MESSAGE_SIZE_FETCH_ITEM: &str = "RFC822.SIZE";
pub(crate) const MAX_RECEIPT_EMAIL_BYTES: u32 = 2 * 1024 * 1024;
const BIR_SENDER_ADDRESS: &str = "ebirforms-noreply@bir.gov.ph";

/// Whether these header bytes name BIR's sender as the one parsed mailbox.
/// IMAP's FROM search is a substring search of the whole header, so a display
/// name containing BIR's address is not enough to open the message.
pub(crate) fn exact_bir_sender_header(header: &[u8]) -> bool {
    // `mail-parser` exposes one From value even when a message carries the header twice.
    // Count the physical header names first: ambiguity is never proof of the exact sender.
    let text = String::from_utf8_lossy(header);
    let from_headers = text
        .lines()
        .filter(|line| {
            !line.starts_with([' ', '\t'])
                && line
                    .as_bytes()
                    .get(..5)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"from:"))
        })
        .count();
    if from_headers != 1 {
        return false;
    }
    let Some(parsed) = mail_parser::MessageParser::default().parse(header) else {
        return false;
    };
    let Some(mail_parser::Address::List(addresses)) = parsed.from() else {
        return false;
    };
    addresses.len() == 1
        && addresses[0]
            .address
            .as_deref()
            .is_some_and(|address| address.eq_ignore_ascii_case(BIR_SENDER_ADDRESS))
}

#[cfg(test)]
thread_local! {
    static TEST_FETCH_TLS_CONNECTOR: std::cell::RefCell<Option<native_tls::TlsConnector>> =
        const { std::cell::RefCell::new(None) };
}

fn fetch_tls_connector() -> Result<native_tls::TlsConnector, anyhow::Error> {
    #[cfg(test)]
    if let Some(connector) = TEST_FETCH_TLS_CONNECTOR.with(|slot| slot.borrow().clone()) {
        return Ok(connector);
    }
    Ok(native_tls::TlsConnector::builder().build()?)
}

/// An unverified stored mail may be re-read so a rule upgrade can improve it, but not
/// on every ordinary poll. The first body read is not counted as a recheck.
const MAX_UNVERIFIED_RECEIPT_MAIL_RECHECKS: i64 = 12;

fn receipt_is_verified(receipt: &SubmissionReceipt) -> bool {
    receipt.authentication.as_ref().is_some_and(|verdict| {
        crate::receipt_auth::receipt_is_authenticated(verdict)
            == crate::receipt_auth::Authenticity::Verified
    })
}

fn receipt_body_reread_due(
    state: &crate::db::ReceiptMailBodyReadState,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if state.auth_rule_version < i64::from(crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION)
    {
        return true;
    }
    if state.recheck_count >= MAX_UNVERIFIED_RECEIPT_MAIL_RECHECKS {
        return false;
    }
    let Some(last_read) = state.last_body_read_at.as_deref() else {
        return true;
    };
    let Ok(last_read) = chrono::DateTime::parse_from_rfc3339(last_read) else {
        return true;
    };
    now >= last_read + chrono::Duration::hours(1)
}

fn fetch_with_auth(
    auth: &dyn ImapAuthenticator,
    host: &str,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    profile: &TaxpayerProfile,
    stop: &dyn Fn() -> bool,
    since: chrono::NaiveDate,
) -> Result<Vec<SubmissionReceipt>, anyhow::Error> {
    let tls = fetch_tls_connector()?;
    let client = imap_connect(host, imap_port(profile), &tls)?;
    let (mut session, new_access_token) = match auth.authenticate(client) {
        Ok(authenticated) => authenticated,
        Err(error) if profile.email_auth_method == EmailAuthMethod::AppPassword => {
            if error
                .downcast_ref::<imap::Error>()
                .is_some_and(|imap_error| matches!(imap_error, imap::Error::No(_)))
            {
                return Err(probe_error(
                    MailProbeFailureKind::LoginRefused,
                    "the mailbox refused the user name or app password",
                ));
            }
            return Err(error);
        }
        Err(error) => return Err(error),
    };

    // Save the new access token if it was refreshed. Fan-out so siblings and
    // the inbox-keyed row do not keep a stale access token beside a live refresh.
    if let Some(token) = new_access_token
        && let Ok(db_guard) = lock_timing::lock(&db)
    {
        let _ = db_guard.update_inbox_oauth_access_token(profile.inbox_email(), &token);
    }

    let mailbox = session.examine("INBOX")?;
    let uidvalidity = mailbox
        .uid_validity
        .ok_or_else(|| anyhow::anyhow!("the IMAP server did not provide UIDVALIDITY"))?;

    // Search ALL BIR confirmation emails from the last 30 days. UIDs, never sequence numbers,
    // connect the header decision to the exact same body even if another client expunges mail.
    let since_date = since.format("%d-%b-%Y").to_string();
    let search_query = format!("FROM \"ebirforms-noreply@bir.gov.ph\" SINCE {}", since_date);
    let uids = session.uid_search(&search_query)?;

    let mut processed = Vec::new();

    for uid in uids {
        if stop() {
            tracing::info!("Email polling stopped early: the queue worker is ending");
            break;
        }
        let mut stored_unverified_reread = false;
        let stored_receipt_id = {
            let db_guard =
                lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("database lock poisoned"))?;
            db_guard.receipt_mail_message_receipt_id(uidvalidity, uid, profile.inbox_email())?
        };
        if let Some(receipt_id) = stored_receipt_id {
            // The mail is already evidence. Do not download it again, but do retry confirmation:
            // it may have arrived before its return was marked Submitted. A metadata row whose
            // receipt row is gone is stale: forget it and fall through to the real mail again.
            let db_guard =
                lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("database lock poisoned"))?;
            if let Some(receipt) = db_guard.get_submission_receipt_by_id(receipt_id)? {
                if receipt_is_verified(&receipt) {
                    let _ = db_guard.confirm_submission_from_receipt(&receipt)?;
                    continue;
                }
                // Unchecked or unverified evidence may improve once the parser/rule or
                // provider shape is fixed, but an ordinary poll re-reads it at most once
                // an hour and only a bounded number of times.
                let state = match db_guard.receipt_mail_rfc_message_id(
                    uidvalidity,
                    uid,
                    profile.inbox_email(),
                )? {
                    Some(message_id) => db_guard.receipt_mail_body_read_state_for_message_id(
                        &message_id,
                        profile.inbox_email(),
                    )?,
                    None => db_guard.receipt_mail_body_read_state(
                        uidvalidity,
                        uid,
                        profile.inbox_email(),
                    )?,
                };
                if state.is_some_and(|state| !receipt_body_reread_due(&state, chrono::Utc::now())) {
                    continue;
                }
                stored_unverified_reread = true;
            } else {
                db_guard.delete_receipt_mail_message(uidvalidity, uid, profile.inbox_email())?;
            }
        }
        let size_messages = session.uid_fetch(uid.to_string(), MESSAGE_SIZE_FETCH_ITEM)?;
        let size = size_messages
            .iter()
            .filter_map(|message| message.size)
            .max();
        let skip_reason = match size {
            None => Some("size_unknown"),
            Some(size) if size > MAX_RECEIPT_EMAIL_BYTES => Some("too_large"),
            _ => None,
        };
        if let Some(reason) = skip_reason {
            let db_guard =
                lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("database lock poisoned"))?;
            db_guard.record_receipt_mail_skip(
                uidvalidity,
                uid,
                profile.inbox_email(),
                reason,
                size,
            )?;
            continue;
        }
        let headers = session.uid_fetch(uid.to_string(), SENDER_HEADER_FETCH_ITEM)?;
        let mut exact_bir_sender = false;
        let mut message_id = None;
        for header in headers.iter().filter_map(|message| message.header()) {
            if exact_bir_sender_header(header) {
                exact_bir_sender = true;
                message_id = mail_parser::MessageParser::default()
                    .parse(header)
                    .and_then(|parsed| parsed.message_id().map(str::to_string));
                break;
            }
        }
        if !exact_bir_sender {
            continue;
        }
        if let Some(message_id) = message_id.as_deref() {
            let stored_receipt_id = {
                let db_guard = lock_timing::lock(&db)
                    .map_err(|_| anyhow::anyhow!("database lock poisoned"))?;
                db_guard.receipt_mail_message_id_receipt_id(message_id, profile.inbox_email())?
            };
            if let Some(receipt_id) = stored_receipt_id {
                let db_guard = lock_timing::lock(&db)
                    .map_err(|_| anyhow::anyhow!("database lock poisoned"))?;
                if let Some(receipt) = db_guard.get_submission_receipt_by_id(receipt_id)? {
                    if receipt_is_verified(&receipt) {
                        let _ = db_guard.confirm_submission_from_receipt(&receipt)?;
                        continue;
                    }
                    let state = db_guard.receipt_mail_body_read_state_for_message_id(
                        message_id,
                        profile.inbox_email(),
                    )?;
                    if state
                        .is_some_and(|state| !receipt_body_reread_due(&state, chrono::Utc::now()))
                    {
                        continue;
                    }
                    stored_unverified_reread = true;
                } else {
                    db_guard.delete_receipt_mail_message_id(message_id, profile.inbox_email())?;
                }
            }
        }
        let messages = session.uid_fetch(uid.to_string(), UNSEEN_SAFE_FETCH_ITEM)?;
        for msg in messages.iter() {
            if let Some(body) = msg.body()
                && let Some(parsed_mail) = mail_parser::MessageParser::default().parse(body)
            {
                let mut text_content = parsed_mail
                    .body_text(0)
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                let html_content = parsed_mail.body_html(0).map(|s| s.into_owned());

                // Sanitize HTML
                let safe_html =
                    html_content.map(|html| ammonia::Builder::default().clean(&html).to_string());

                // If text_content is empty but we have HTML, use html2text to render it
                if text_content.is_empty()
                    && let Some(html) = &safe_html
                {
                    text_content = html2text::from_read(html.as_bytes(), 80).unwrap_or_default();
                }

                // When the message arrived, from its Date header. BIR's own
                // received stamp is parsed from the body separately.
                let email_received_at = parsed_mail.date().map(|date| date.to_rfc3339());

                match parse_bir_receipt_email(&text_content, safe_html) {
                    Ok(receipt) => {
                        let authentication =
                            crate::receipt_auth::authentication_verdict_for_message(body, host);
                        let mut pending_notice = false;
                        if let Ok(db_guard) = lock_timing::lock(&db)
                            && let Ok((submission_receipt, _is_new)) = db_guard
                                .save_submission_receipt_with_email_date_and_authentication(
                                    &receipt,
                                    email_received_at.as_deref(),
                                    Some(&authentication),
                                )
                        {
                            if let Some(receipt_id) = submission_receipt.id {
                                let _ = db_guard.save_receipt_mail_message_with_id(
                                    receipt_id,
                                    uidvalidity,
                                    uid,
                                    profile.inbox_email(),
                                    message_id.as_deref(),
                                );
                            }
                            if stored_unverified_reread {
                                let _ = db_guard.record_receipt_mail_recheck(
                                    uidvalidity,
                                    uid,
                                    profile.inbox_email(),
                                    message_id.as_deref(),
                                );
                            }
                            // Always attempt confirm. A previous poll may have
                            // saved the receipt while Submitted→Confirmed was
                            // ignored (clock skew, 1601-C matcher gap). The content
                            // key makes a second save of the same receipt a no-op;
                            // confirm of an already-Confirmed row is Ignored.
                            let confirmed = match db_guard
                                .confirm_submission_from_receipt(&submission_receipt)
                            {
                                Ok(crate::db::ReceiptConfirmationOutcome::Confirmed) => true,
                                Ok(crate::db::ReceiptConfirmationOutcome::Ignored) => false,
                                Err(error) => {
                                    tracing::warn!(
                                        "Receipt {} was saved but could not confirm a submission: {}",
                                        crate::logging::submission_filename_for_log(
                                            &submission_receipt.filename
                                        ),
                                        error
                                    );
                                    false
                                }
                            };
                            if confirmed
                                && let Some((tin, form_type, period)) =
                                    crate::receipt::split_bir_filename(&submission_receipt.filename)
                            {
                                let form_code =
                                    crate::background_cron::form_code_from_form_type(&form_type)
                                        .to_string();
                                let period_label =
                                    if crate::filing_queue::is_audited_1601c_receipt_form_type(
                                        &form_type,
                                    ) {
                                        crate::filing_queue::parse_1601c_period(&period).map(
                                            |(year, month)| {
                                                crate::background_cron::monthly_period_label(
                                                    year, month,
                                                )
                                            },
                                        )
                                    } else {
                                        crate::db::parse_2551q_period(&period).map(
                                            |(year, quarter)| {
                                                crate::background_cron::quarterly_period_label(
                                                    year, quarter,
                                                )
                                            },
                                        )
                                    };
                                if let Some(period_label) = period_label {
                                    let taxpayer_name = db_guard
                                        .get_profile(&tin)
                                        .ok()
                                        .flatten()
                                        .map(|profile| profile.full_name.clone())
                                        .unwrap_or_else(|| tin.clone());
                                    let bir_filename = format!("{tin}-{form_type}-{period}.xml");
                                    let (title, body) =
                                        crate::background_cron::confirmation_alert_text(
                                            &taxpayer_name,
                                            &crate::naming::Tin::dashed_display(&tin),
                                            &form_code,
                                            &period_label,
                                            &bir_filename,
                                            &crate::background_cron::display_received_at(
                                                &submission_receipt.received_date,
                                                &submission_receipt.received_time,
                                            ),
                                            profile.inbox_email(),
                                        );
                                    crate::background_cron::record_confirmation_alert(
                                        &db_guard,
                                        &tin,
                                        &form_code,
                                        &period_label,
                                        &title,
                                        &body,
                                        &taxpayer_name,
                                    );
                                    // Sent after the lock below: the banner spawns a process.
                                    pending_notice = true;
                                }
                            }
                            processed.push(submission_receipt);
                        }
                        if pending_notice {
                            crate::background_cron::send_notice(
                                crate::notification::NotificationKind::ConfirmationArrived,
                            );
                        }
                    }
                    Err(e) => {
                        // If it's truly an email from BIR but we failed to parse it, log it.
                        if text_content.contains("This confirms receipt of your submission") {
                            let (body_len, body_sha256) =
                                receipt_body_log_fingerprint(&text_content);
                            tracing::error!(
                                body_len,
                                body_sha256 = %body_sha256,
                                "Failed to parse BIR receipt email. Error: {}",
                                receipt_parse_error_for_log(&format!("{e:?}"))
                            );
                        }
                    }
                }
            }
        }
    }

    session.logout()?;
    Ok(processed)
}

fn receipt_parse_error_for_log(error_text: &str) -> String {
    crate::logging::redact_external_text_for_log(error_text)
}

fn poll_failure_error_for_log(error_text: &str) -> String {
    crate::logging::redact_external_text_for_log(error_text)
}

/// Fetch emails for a specific email address, across all profiles.
/// Returns (poll_success, still_pending_forms, error_message).
///
/// This is the explicit check ("Check now"): beside returns waiting within the window it also searches for one past
/// it, back to the day before its oldest unconfirmed send (at most a year), so a BIR email that came late is found.
pub fn fetch_and_process_emails_for_address(
    email_address: &str,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
) -> (bool, bool, Option<String>) {
    poll_inbox(email_address, db, &|| false, true)
}

/// [`fetch_and_process_emails_for_address`] for the queue worker: it stops between messages once `stop` says so (the
/// worker is ending), and every read and write on the connection gives up after 30 seconds.
#[cfg(test)]
static BACKGROUND_POLL_CONTEXTS: std::sync::LazyLock<
    std::sync::Mutex<Vec<Option<crate::account_session::OwnerKey>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

#[cfg(test)]
pub(crate) fn background_poll_contexts_for_tests()
-> std::sync::MutexGuard<'static, Vec<Option<crate::account_session::OwnerKey>>> {
    BACKGROUND_POLL_CONTEXTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
static BACKGROUND_POLL_HOOK: std::sync::Mutex<Option<fn()>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub(crate) fn set_background_poll_hook_for_tests(hook: Option<fn()>) {
    *BACKGROUND_POLL_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = hook;
}

pub fn fetch_and_process_emails_for_address_until(
    email_address: &str,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    stop: &dyn Fn() -> bool,
) -> (bool, bool, Option<String>) {
    #[cfg(test)]
    {
        background_poll_contexts_for_tests().push(
            crate::account_session::SEND_CONTEXT
                .try_with(|context| context.owner.clone())
                .ok(),
        );
        let hook = *BACKGROUND_POLL_HOOK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(hook) = hook {
            hook();
        }
    }
    poll_inbox(email_address, db, stop, false)
}

/// The background poll (`explicit` false) or an explicit check of `email_address`; see [`search_since`].
fn poll_inbox(
    email_address: &str,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
    stop: &dyn Fn() -> bool,
    explicit: bool,
) -> (bool, bool, Option<String>) {
    let (profile, still_pending, since, verification_missing) = {
        let db_guard = match lock_timing::lock(&db) {
            Ok(g) => g,
            // Still pending: a lock failure says nothing about the inbox, so the job keeps its place.
            Err(e) => return (false, true, Some(format!("DB lock failed: {}", e))),
        };
        // Waiting goes by each return's own state and send time, never the calendar year.
        let now = chrono::Utc::now();
        let plan = plan_email_poll_for_address(&db_guard, email_address, now);
        let since = search_since(&db_guard, email_address, now, explicit);
        let verification_missing = match db_guard.list_profiles() {
            Ok(profiles) => profiles.into_iter().any(|profile| {
                inbox_emails_match(profile.inbox_email(), email_address)
                    && profile.email_tracking_enabled
                    && profile.email_auth_method == crate::profile::EmailAuthMethod::AppPassword
                    && profile
                        .imap_app_password
                        .as_deref()
                        .is_some_and(|password| !password.trim().is_empty())
                    && !profile.has_verified_imap_app_password()
            }),
            Err(_) => {
                return (
                    false,
                    true,
                    Some("The mail check could not read the filing state; try again.".to_string()),
                );
            }
        };
        (
            plan.auth_profile,
            plan.still_pending,
            since,
            verification_missing,
        )
    };

    let Some(since) = since else {
        return (true, false, None);
    };

    if let Some(profile) = profile {
        // A Google grant in a build that cannot renew it: said once (one alert, one banner), and the poll stops rather
        // than failing the same way every interval. Only a grant that is really stored: after Disconnect the method
        // may still read GoogleOAuth with no grant, and that is not a connection to warn about.
        if google_grant_unusable(&profile, google_sign_in_available()) {
            return google_unavailable_poll(&db, &profile);
        }
        match fetch_and_process_emails_until(&profile, db.clone(), stop, since) {
            Ok(_) => {
                let db_guard = match lock_timing::lock(&db) {
                    Ok(g) => g,
                    Err(_) => return (false, true, Some("DB lock failed after fetch".to_string())),
                };
                let mut remaining_pending = false;
                let now = chrono::Utc::now();
                let profiles = match db_guard.list_profiles() {
                    Ok(profiles) => profiles,
                    Err(_) => {
                        return (
                            false,
                            true,
                            Some(
                                "The mail check could not read the filing state; try again."
                                    .to_string(),
                            ),
                        );
                    }
                };
                for p in profiles {
                    // A dry run waits for no email: only a real send keeps the poll on.
                    if inbox_emails_match(p.inbox_email(), email_address) {
                        match db_guard.has_return_awaiting_bir_email(&p.tin.full(), now) {
                            Ok(true) => remaining_pending = true,
                            Ok(false) => {}
                            Err(_) => return (
                                false,
                                true,
                                Some(
                                    "The mail check could not read the filing state; try again."
                                        .to_string(),
                                ),
                            ),
                        }
                    }
                }
                // The connection works, so clear any standing alert for every
                // TIN that shares this inbox. Done here rather than only when
                // the user clicks Reconnect, so a token that starts working
                // again for any reason stops nagging.
                let _ = db_guard.resolve_google_oauth_alerts_for_inbox(email_address);
                (true, remaining_pending, None)
            }
            Err(e) => {
                // The failure record uses the narrow person-facing copy; the
                // log line applies the full external mask to it.
                let err_msg = super::masked_external_error_text(&e);
                tracing::warn!(
                    "Email polling failed for {}: {}",
                    crate::logging::mask_emails(email_address),
                    poll_failure_error_for_log(&err_msg)
                );

                // A missing refresh is "not connected", not a failed refresh.
                // Reconnect nags belong to a grant Google actually rejected.
                let recorded = if profile.has_usable_oauth_refresh() {
                    lock_timing::lock(&db)
                        .ok()
                        .and_then(|db_guard| record_poll_failure(&db_guard, &profile, &err_msg))
                } else {
                    None
                };
                // After the guard above is dropped: the banner can spawn a
                // process, and the UI thread waits on this lock.
                if let Some(outcome) = recorded {
                    crate::notification::notify_alert_if_newly_active(outcome);
                }
                (false, still_pending, Some(err_msg))
            }
        }
    } else if verification_missing {
        (
            false,
            true,
            Some("Verify your mailbox again to continue receipt tracking.".to_string()),
        )
    } else {
        (
            false,
            false,
            Some("No profile found matching the inbox".to_string()),
        )
    }
}

/// What a parse failure may say about a BIR email body without quoting any of
/// it: its byte length and SHA-256, so two reports can be compared.
fn receipt_body_log_fingerprint(body: &str) -> (usize, String) {
    use sha2::{Digest, Sha256};
    (body.len(), hex::encode(Sha256::digest(body.as_bytes())))
}

const POLL_FAILURE_TITLE: &str = "Email confirmation checking has stopped";

/// A stored Google grant this build cannot renew (`available`: whether Google's sign-in is in the build).
fn google_grant_unusable(profile: &TaxpayerProfile, available: bool) -> bool {
    profile.email_auth_method == EmailAuthMethod::GoogleOAuth
        && profile.has_usable_oauth_refresh()
        && !available
}

/// The poll of an inbox connected to Google in a build that cannot renew the grant: one alert (with nothing to click:
/// Reconnect cannot work here), its banner only the first time, and nothing left pending, so the job ends instead of
/// failing every interval. Returns what `fetch_and_process_emails_for_address_until` returns.
fn google_unavailable_poll(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    profile: &TaxpayerProfile,
) -> (bool, bool, Option<String>) {
    let recorded = lock_timing::lock(db)
        .ok()
        .and_then(|db_guard| record_google_unavailable(&db_guard, profile));
    if let Some(outcome) = recorded {
        crate::notification::notify_alert_if_newly_active(outcome);
    }
    (false, false, Some(GOOGLE_NOT_IN_THIS_VERSION.to_string()))
}

/// The alert [`google_unavailable_poll`] records: the same kind and title as a failed poll, in plain words.
fn record_google_unavailable(
    db: &Database,
    profile: &TaxpayerProfile,
) -> Option<crate::db::AlertRecordOutcome> {
    db.record_alert(
        Some(&profile.tin.full()),
        crate::db::alert_kinds::GOOGLE_OAUTH_REFRESH_FAILED,
        crate::db::AlertSeverity::Error,
        POLL_FAILURE_TITLE,
        GOOGLE_NOT_IN_THIS_VERSION,
        crate::db::AlertAction::None,
    )
    .ok()
}

/// Record that polling `profile`'s confirmation inbox failed. Returns what
/// the record did; the caller decides on the banner once it has let go of
/// `db`'s lock, because posting one can spawn a process.
fn record_poll_failure(
    db: &Database,
    profile: &TaxpayerProfile,
    err_msg: &str,
) -> Option<crate::db::AlertRecordOutcome> {
    db.record_alert(
        Some(&profile.tin.full()),
        crate::db::alert_kinds::GOOGLE_OAUTH_REFRESH_FAILED,
        crate::db::AlertSeverity::Error,
        POLL_FAILURE_TITLE,
        err_msg,
        crate::db::AlertAction::ReconnectGoogleAccount,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::AlertRecordOutcome;

    const INBOX: &str = "filer@example.com";

    fn at(time: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(time)
            .expect("an RFC 3339 time")
            .with_timezone(&chrono::Utc)
    }

    fn day(text: &str) -> chrono::NaiveDate {
        chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("a day")
    }

    /// The lab taxpayer on `INBOX` with one 1601C of December 2025: sent by the worker's own path and given the send
    /// time `sent` (`None`: none), or, when `sent_at_all` is false, only a draft.
    fn inbox_with(sent_at_all: bool, sent: Option<&str>) -> Database {
        let db = Database::open_ephemeral().unwrap();
        let mut profile = crate::filing_queue::mandatory_lab_1601c_profile();
        profile.imap_email = Some(INBOX.to_string());
        profile.email_tracking_enabled = true;
        let tin = profile.tin.full();
        db.save_profile(profile).unwrap();
        let mut draft = crate::filing_queue::mandatory_lab_1601c_draft_for(2025, 12);
        if !sent_at_all {
            db.save_1601c_draft(&draft).unwrap();
            return db;
        }
        draft.transition_to_queued().unwrap();
        db.save_queued_1601c_draft(&draft).unwrap();
        let claim = db
            .claim_queued_1601c_submission(
                &draft.tin,
                draft.taxable_year,
                draft.month,
                &draft.queued_submission_fingerprint,
                &draft.next_retry_at,
                0,
            )
            .unwrap();
        let crate::db::Claim1601CSubmissionResult::Claimed {
            draft: mut claimed,
            token,
        } = claim
        else {
            panic!("expected a claim");
        };
        claimed.transition_to_submitted(draft.default_submission_filename(), false);
        db.finish_claimed_1601c_submission(&claimed, &token)
            .unwrap();
        db.set_sent_at_for_tests(&tin, sent);
        db
    }

    /// A migrated mailbox whose verification was lost is asked to verify again; an explicit
    /// check of a still-unconfirmed return is not archived away as a failed job.
    #[test]
    fn a_missing_mailbox_verification_never_archives_an_explicit_check() {
        let db = inbox_with(true, Some("2027-01-20T10:00:00+08:00"));
        let tin = crate::filing_queue::mandatory_lab_1601c_profile()
            .tin
            .full();
        let mut profile = db.get_profile_by_tin(&tin).unwrap().unwrap();
        profile.imap_app_password = Some("fixture-password".to_string());
        profile.imap_host = Some("imap.example.test".to_string());
        profile.imap_port = Some(993);
        db.save_profile(profile).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(db));
        let (poll_success, still_pending, message) =
            fetch_and_process_emails_for_address(INBOX, db);
        assert!(
            !poll_success,
            "missing verification is not a failed mail-check job"
        );
        assert!(still_pending, "the unconfirmed return is not archived away");
        assert_eq!(
            message.as_deref(),
            Some("Verify your mailbox again to continue receipt tracking.")
        );
    }

    /// #508 D1: a return sent 40 days ago whose BIR email came late. The background poll no longer searches for it; an
    /// explicit check does, from the day before it was sent, so its email is found and the return confirmed.
    #[test]
    fn an_explicit_check_searches_back_to_a_return_past_the_window() {
        let db = inbox_with(true, Some("2026-12-20T10:00:00+08:00"));
        let now = at("2027-01-29T03:00:00Z");
        assert_eq!(search_since(&db, INBOX, now, false), None);
        assert_eq!(search_since(&db, INBOX, now, true), Some(day("2026-12-19")));
    }

    /// Within the window both search from the window's start, one day early (#508 D2: IMAP `SINCE` is a whole day in
    /// the server's timezone); an explicit check reaches the day before the send when that is earlier.
    #[test]
    fn a_waiting_return_is_searched_from_the_window_with_a_day_to_spare() {
        let db = inbox_with(true, Some("2027-01-20T10:00:00+08:00"));
        let now = at("2027-01-29T03:00:00Z");
        let window = day("2026-12-29");
        assert_eq!(window_since(now), window);
        assert_eq!(search_since(&db, INBOX, now, false), Some(window));
        assert_eq!(search_since(&db, INBOX, now, true), Some(window));
    }

    /// Nothing unconfirmed (only a draft, never sent): neither searches.
    #[test]
    fn nothing_unconfirmed_is_not_searched_for() {
        let db = inbox_with(false, None);
        let now = at("2027-01-29T03:00:00Z");
        assert_eq!(search_since(&db, INBOX, now, false), None);
        assert_eq!(search_since(&db, INBOX, now, true), None);
    }

    /// #508 D3/D4: a Submitted return with no readable send time is past the window, never untracked: the background
    /// poll leaves it, an explicit check searches the whole year back.
    #[test]
    fn a_return_without_a_send_time_is_past_the_window_and_searched_a_year_back() {
        for sent in [None, Some(""), Some("not a time")] {
            let db = inbox_with(true, sent);
            let now = at("2027-01-29T03:00:00Z");
            let tin = crate::filing_queue::mandatory_lab_1601c_profile()
                .tin
                .full();
            assert!(
                !db.has_return_awaiting_bir_email(&tin, now).unwrap(),
                "{sent:?}"
            );
            assert!(
                db.has_return_past_bir_email_window(&tin, now).unwrap(),
                "{sent:?}"
            );
            assert_eq!(search_since(&db, INBOX, now, false), None, "{sent:?}");
            assert_eq!(
                search_since(&db, INBOX, now, true),
                Some(day("2026-01-29")),
                "{sent:?}"
            );
        }
    }

    fn juana() -> TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Juana Santos",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "rdo_code": "040",
            "line_of_business": "Retail",
            "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600",
            "phone": "0280000000",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        }))
        .unwrap()
    }

    /// T4: recording a failed poll posts nothing itself. It hands the
    /// outcome back so the banner goes out after the guard is dropped, and
    /// only the first report of a standing failure is news.
    #[test]
    fn a_failed_poll_is_recorded_and_its_banner_left_to_the_caller() {
        let db = Database::open_ephemeral().unwrap();
        let profile = juana();
        assert_eq!(
            record_poll_failure(&db, &profile, "invalid_grant"),
            Some(AlertRecordOutcome::Created)
        );
        assert_eq!(
            record_poll_failure(&db, &profile, "invalid_grant"),
            Some(AlertRecordOutcome::StillActive)
        );
        let alerts = db.list_active_alerts(Some(&profile.tin.full())).unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].title, POLL_FAILURE_TITLE);
        assert_eq!(alerts[0].detail, "invalid_grant");
        assert_eq!(alerts[0].occurrences, 2);
    }

    #[test]
    fn a_receipt_body_log_fingerprint_is_length_and_hash_only() {
        let body = "This confirms receipt of your submission for TIN 00012345300000, taxpayer Juana Santos";
        let (len, hash) = receipt_body_log_fingerprint(body);
        assert_eq!(len, body.len());
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()), "{hash}");
        assert!(!hash.contains("00012345300000"));
        assert!(!hash.contains("Juana"));
    }

    /// #504 review: only a stored grant is "a Google grant this build cannot renew". After Disconnect the method can
    /// still read GoogleOAuth with no grant; that profile gets no "disconnect" alert, and a build with Google gets none.
    #[test]
    fn only_a_stored_grant_is_unusable_without_google() {
        let mut profile = juana();
        profile.email_auth_method = EmailAuthMethod::GoogleOAuth;
        assert!(
            !google_grant_unusable(&profile, false),
            "disconnected: no grant"
        );
        profile.oauth_refresh_token = Some("refresh".to_string());
        assert!(google_grant_unusable(&profile, false));
        assert!(
            !google_grant_unusable(&profile, true),
            "a build with Google renews it"
        );
        profile.email_auth_method = EmailAuthMethod::AppPassword;
        assert!(
            !google_grant_unusable(&profile, false),
            "an app password is not a grant"
        );
    }

    /// A Google grant in a build without Google: one alert in plain words with nothing to click, recorded again only as
    /// a repeat (no second banner), and the poll reports nothing pending, so its job ends.
    #[test]
    fn a_google_grant_without_google_is_said_once_and_the_poll_ends() {
        let db = Database::open_ephemeral().unwrap();
        let profile = juana();
        assert_eq!(
            record_google_unavailable(&db, &profile),
            Some(AlertRecordOutcome::Created)
        );
        assert_eq!(
            record_google_unavailable(&db, &profile),
            Some(AlertRecordOutcome::StillActive)
        );
        let alerts = db.list_active_alerts(Some(&profile.tin.full())).unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].detail, GOOGLE_NOT_IN_THIS_VERSION);
        assert!(!alerts[0].detail.contains("GOOGLE_CLIENT_ID"));

        let shared =
            std::sync::Arc::new(std::sync::Mutex::new(Database::open_ephemeral().unwrap()));
        let (ok, still_pending, message) = google_unavailable_poll(&shared, &profile);
        assert!(!ok);
        assert!(!still_pending);
        assert_eq!(message.as_deref(), Some(GOOGLE_NOT_IN_THIS_VERSION));
    }

    /// The IMAP connection waits at most 30 seconds on a read or a write (a loopback listener stands in for the server;
    /// nothing leaves this computer).
    #[test]
    fn the_imap_connection_has_read_and_write_timeouts() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = imap_tcp_stream("127.0.0.1", port).expect("connected");
        assert_eq!(stream.read_timeout().unwrap(), Some(IMAP_IO_TIMEOUT));
        assert_eq!(stream.write_timeout().unwrap(), Some(IMAP_IO_TIMEOUT));
        assert_eq!(IMAP_IO_TIMEOUT, std::time::Duration::from_secs(30));
    }
    #[test]
    fn receipt_bodies_are_fetched_with_body_peek() {
        assert_eq!(UNSEEN_SAFE_FETCH_ITEM, "BODY.PEEK[]");
    }

    /// A probe error carries one of the four failure families the picker may say. These are the mock half
    /// of the failure matrix; the local servers below exercise the real connection steps they tag.
    #[test]
    fn probe_failures_have_the_four_person_facing_names() {
        for (kind, name) in [
            (
                MailProbeFailureKind::ServerNotReached,
                "could not reach the mail server, try again",
            ),
            (
                MailProbeFailureKind::SecureConnectionFailed,
                "secure connection failed",
            ),
            (MailProbeFailureKind::LoginRefused, "login refused"),
            (MailProbeFailureKind::NotMailServer, "not a mail server"),
        ] {
            let error = probe_error(kind, "mock detail without credentials");
            assert_eq!(error.downcast_ref::<MailProbeError>().unwrap().kind(), kind);
            assert_eq!(
                error
                    .downcast_ref::<MailProbeError>()
                    .unwrap()
                    .kind()
                    .name(),
                name
            );
        }
    }

    fn probe_kind(error: &anyhow::Error) -> MailProbeFailureKind {
        error.downcast_ref::<MailProbeError>().unwrap().kind()
    }

    #[test]
    fn probe_errors_stay_tagged_while_external_detail_is_masked() {
        let error = probe_error(
            MailProbeFailureKind::LoginRefused,
            "server said password=hunter2; TIN 1234567890000",
        );
        let error = masked_probe_error(error);
        assert_eq!(probe_kind(&error), MailProbeFailureKind::LoginRefused);
        assert!(!error.to_string().contains("hunter2"), "{error}");
        assert!(!error.to_string().contains("1234567890000"), "{error}");
    }

    fn probe_profile(port: u16) -> TaxpayerProfile {
        let mut profile = juana();
        profile.email_auth_method = EmailAuthMethod::AppPassword;
        profile.imap_email = Some("inbox@example.test".to_string());
        profile.imap_host = Some("localhost".to_string());
        profile.imap_port = Some(port);
        // Invented fixture material only; it is never a real mailbox password and is never printed.
        profile.imap_app_password = Some("fixture-app-password".to_string());
        profile
    }

    #[test]
    fn an_empty_app_password_is_login_refused_with_what_to_type() {
        let mut profile = probe_profile(993);
        profile.imap_app_password = None;
        let error = test_connection(&profile).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::LoginRefused);
        assert!(
            error.to_string().contains("type an app password"),
            "{error}"
        );
    }

    #[test]
    fn missing_google_tokens_are_login_refused_without_raw_constructor_text() {
        let mut profile = probe_profile(993);
        profile.email_auth_method = EmailAuthMethod::GoogleOAuth;
        profile.oauth_access_token = None;
        profile.oauth_refresh_token = None;
        let error = test_connection(&profile).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::LoginRefused);
        assert!(error.to_string().starts_with("login refused:"), "{error}");
        assert!(
            error.to_string().contains("reconnect the Google account"),
            "{error}"
        );
    }

    #[test]
    fn a_server_that_does_not_answer_is_server_not_reached() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let mut profile = probe_profile(port);
        profile.imap_host = Some("127.0.0.1".to_string());
        let error = test_connection(&profile).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::ServerNotReached);
    }

    #[test]
    fn a_plain_server_is_secure_connection_failed() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                drop(stream);
            }
        });
        let mut profile = probe_profile(port);
        profile.imap_host = Some("127.0.0.1".to_string());
        let error = test_connection(&profile).unwrap_err();
        assert_eq!(
            probe_kind(&error),
            MailProbeFailureKind::SecureConnectionFailed
        );
    }

    /// A self-signed localhost certificate in memory. The client trusts this exact certificate.
    /// Windows SChannel can lose the private-key association when many PKCS#12 imports race, so one
    /// process shares one imported test identity rather than importing one in every parallel test.
    fn local_tls() -> (native_tls::TlsConnector, native_tls::Identity) {
        static LOCAL_TLS: std::sync::OnceLock<(native_tls::TlsConnector, native_tls::Identity)> =
            std::sync::OnceLock::new();
        LOCAL_TLS.get_or_init(new_local_tls).clone()
    }

    fn new_local_tls() -> (native_tls::TlsConnector, native_tls::Identity) {
        // Schannel imports a PKCS#12 identity. OpenSSL makes the localhost certificate and key in memory.
        use openssl::asn1::Asn1Time;
        use openssl::bn::BigNum;
        use openssl::hash::MessageDigest;
        use openssl::pkey::PKey;
        use openssl::rsa::Rsa;
        use openssl::x509::X509NameBuilder;
        use openssl::x509::extension::{ExtendedKeyUsage, SubjectAlternativeName};

        let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
        let mut name = X509NameBuilder::new().unwrap();
        name.append_entry_by_text("CN", "localhost").unwrap();
        let name = name.build();
        let mut cert = openssl::x509::X509::builder().unwrap();
        cert.set_version(2).unwrap();
        let serial = BigNum::from_u32(1).unwrap().to_asn1_integer().unwrap();
        cert.set_serial_number(&serial).unwrap();
        cert.set_subject_name(&name).unwrap();
        cert.set_issuer_name(&name).unwrap();
        cert.set_not_before(Asn1Time::days_from_now(0).unwrap().as_ref())
            .unwrap();
        cert.set_not_after(Asn1Time::days_from_now(1).unwrap().as_ref())
            .unwrap();
        cert.set_pubkey(&key).unwrap();
        let san = SubjectAlternativeName::new()
            .dns("localhost")
            .build(&cert.x509v3_context(None, None))
            .unwrap();
        cert.append_extension(san).unwrap();
        let eku = ExtendedKeyUsage::new().server_auth().build().unwrap();
        cert.append_extension(eku).unwrap();
        cert.sign(&key, MessageDigest::sha256()).unwrap();
        let cert = cert.build();
        let pkcs12 = openssl::pkcs12::Pkcs12::builder()
            .name("localhost")
            .pkey(&key)
            .cert(&cert)
            .build2("local-test-certificate")
            .unwrap()
            .to_der()
            .unwrap();
        let identity =
            native_tls::Identity::from_pkcs12(&pkcs12, "local-test-certificate").unwrap();
        let root = native_tls::Certificate::from_der(&cert.to_der().unwrap()).unwrap();
        let connector = native_tls::TlsConnector::builder()
            .add_root_certificate(root)
            .build()
            .unwrap();
        (connector, identity)
    }

    fn read_imap_line(stream: &mut impl std::io::Read) -> String {
        let mut line = Vec::new();
        let mut byte = [0_u8; 1];
        loop {
            match stream.read(&mut byte) {
                Ok(0) => break,
                Ok(_) => {
                    line.push(byte[0]);
                    if byte[0] == b'\n' || line.len() > 4096 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&line).to_string()
    }

    fn answer_imap(tag: &str, command: &str) -> Option<String> {
        let upper = command.to_ascii_uppercase();
        if upper.contains(" LOGIN ") {
            Some(format!("{tag} OK login completed\r\n"))
        } else if upper.contains(" EXAMINE ") {
            Some(format!(
                "* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n* 0 EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 123] uid validity\r\n{tag} OK [READ-ONLY] examine completed\r\n"
            ))
        } else if upper.contains(" LOGOUT") {
            Some(format!(
                "* BYE logging out\r\n{tag} OK logout completed\r\n"
            ))
        } else {
            Some(format!("{tag} OK completed\r\n"))
        }
    }

    /// One local TLS IMAP-shaped server. `refuse_login` answers LOGIN with NO; otherwise it answers enough
    /// for the probe and records the exact commands it was sent.
    fn local_imap_server(
        identity: native_tls::Identity,
        refuse_login: bool,
        greeting: Option<&'static str>,
    ) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let commands = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = commands.clone();
        std::thread::spawn(move || {
            let acceptor = native_tls::TlsAcceptor::new(identity).unwrap();
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let Ok(mut tls) = acceptor.accept(stream) else {
                return;
            };
            use std::io::Write;
            if let Some(greeting) = greeting {
                let _ = tls.write_all(greeting.as_bytes());
                let _ = tls.flush();
            } else {
                return;
            }
            loop {
                let line = read_imap_line(&mut tls);
                if line.trim().is_empty() {
                    break;
                }
                let tag = line.split_whitespace().next().unwrap_or("a").to_string();
                let recorded = if line.to_ascii_uppercase().contains(" LOGIN ") {
                    format!("{tag} LOGIN <redacted>\r\n")
                } else {
                    line.clone()
                };
                seen.lock().unwrap().push(recorded);
                let answer = if refuse_login && line.to_ascii_uppercase().contains(" LOGIN ") {
                    Some(format!("{tag} NO login refused\r\n"))
                } else if refuse_login {
                    Some(format!("{tag} OK completed\r\n"))
                } else {
                    answer_imap(&tag, &line)
                };
                if let Some(answer) = answer {
                    let _ = tls.write_all(answer.as_bytes());
                    let _ = tls.flush();
                }
                if line.to_ascii_uppercase().contains(" LOGOUT")
                    || (refuse_login && line.to_ascii_uppercase().contains(" LOGIN "))
                {
                    break;
                }
            }
        });
        (port, commands)
    }

    #[test]
    fn a_login_no_is_login_refused() {
        let (connector, identity) = local_tls();
        let (port, _) = local_imap_server(
            identity,
            true,
            Some("* OK local IMAP test server ready\r\n"),
        );
        let profile = probe_profile(port);
        let error = test_connection_with_connector(&profile, &connector).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::LoginRefused);
    }

    /// A server that accepts LOGIN and EXAMINE, then drops the connection before LOGOUT.
    fn local_imap_server_closing_after_examine(identity: native_tls::Identity) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let acceptor = native_tls::TlsAcceptor::new(identity).unwrap();
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let Ok(mut tls) = acceptor.accept(stream) else {
                return;
            };
            use std::io::Write;
            let _ = tls.write_all(b"* OK local IMAP test server ready\r\n");
            loop {
                let line = read_imap_line(&mut tls);
                if line.trim().is_empty() {
                    break;
                }
                let tag = line.split_whitespace().next().unwrap_or("a").to_string();
                if let Some(answer) = answer_imap(&tag, &line) {
                    let _ = tls.write_all(answer.as_bytes());
                    let _ = tls.flush();
                }
                if line.to_ascii_uppercase().contains(" EXAMINE ") {
                    break;
                }
            }
        });
        port
    }

    #[test]
    fn a_logout_failure_is_tagged_instead_of_raw() {
        let (connector, identity) = local_tls();
        let port = local_imap_server_closing_after_examine(identity);
        let profile = probe_profile(port);
        let error = test_connection_with_connector(&profile, &connector).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::NotMailServer);
    }

    #[test]
    fn a_tls_server_without_an_imap_greeting_is_not_a_mail_server() {
        let (connector, identity) = local_tls();
        let (port, _) = local_imap_server(identity, false, None);
        let profile = probe_profile(port);
        let error = test_connection_with_connector(&profile, &connector).unwrap_err();
        assert_eq!(probe_kind(&error), MailProbeFailureKind::NotMailServer);
    }

    /// The probe examines the inbox read-only. SELECT would let the server mark mail seen; EXAMINE does not.
    #[test]
    fn the_connection_probe_examines_the_inbox_read_only() {
        let (connector, identity) = local_tls();
        let (port, commands) = local_imap_server(
            identity,
            false,
            Some("* OK local IMAP test server ready\r\n"),
        );
        let profile = probe_profile(port);
        test_connection_with_connector(&profile, &connector).unwrap();
        for _ in 0..40 {
            if commands
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.to_ascii_uppercase().contains("EXAMINE"))
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let transcript = commands.lock().unwrap().join("");
        assert!(
            transcript.to_ascii_uppercase().contains("EXAMINE"),
            "{transcript}"
        );
        assert!(
            !transcript.to_ascii_uppercase().contains("SELECT"),
            "{transcript}"
        );
        assert!(
            !transcript.contains("fixture-app-password"),
            "the test never logs credentials"
        );
    }

    /// One loopback IMAP server with two matching search hits: a display-name look-alike and a real BIR message.
    /// It records the exact FETCH commands and answers enough of the real fetch path for them.
    fn local_imap_fetch_server(
        identity: native_tls::Identity,
        look_alike: String,
        bir: String,
    ) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        local_imap_fetch_server_sized(identity, look_alike, bir, 100)
    }

    fn local_imap_fetch_server_sized(
        identity: native_tls::Identity,
        look_alike: String,
        bir: String,
        reported_size: u32,
    ) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        local_imap_fetch_server_shifted(identity, look_alike, bir, reported_size, 0)
    }

    fn local_imap_fetch_server_shifted(
        identity: native_tls::Identity,
        look_alike: String,
        bir: String,
        reported_size: u32,
        uid_shift: u32,
    ) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let commands = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = commands.clone();
        std::thread::spawn(move || {
            let acceptor = native_tls::TlsAcceptor::new(identity).unwrap();
            loop {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(mut tls) = acceptor.accept(stream) else {
                    return;
                };
                use std::io::Write;
                let _ = tls.write_all(b"* OK local IMAP test server ready\r\n");
                let header_of = |message: &str| {
                    message
                        .split("\r\n\r\n")
                        .next()
                        .unwrap_or(message)
                        .to_string()
                        + "\r\n\r\n"
                };
                loop {
                    let line = read_imap_line(&mut tls);
                    if line.trim().is_empty() {
                        break;
                    }
                    let tag = line.split_whitespace().next().unwrap_or("a").to_string();
                    let upper = line.to_ascii_uppercase();
                    let recorded = if upper.contains(" LOGIN ") {
                        format!("{tag} LOGIN <redacted>\r\n")
                    } else {
                        line.clone()
                    };
                    seen.lock().unwrap().push(recorded);
                    let answer = if upper.contains(" LOGIN ") {
                        format!("{tag} OK login completed\r\n")
                    } else if upper.contains(" EXAMINE ") {
                        format!(
                            "* 2 EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 123] uid validity\r\n{tag} OK [READ-ONLY] examine completed\r\n"
                        )
                    } else if upper.contains(" UID SEARCH ") {
                        format!(
                            "* SEARCH {} {}\r\n{tag} OK search completed\r\n",
                            1 + uid_shift,
                            2 + uid_shift
                        )
                    } else if upper.contains(" UID FETCH ") {
                        let uid = upper
                            .split_whitespace()
                            .nth(3)
                            .and_then(|part| part.parse::<u32>().ok())
                            .unwrap_or(0);
                        let seq = uid;
                        if upper.contains("RFC822.SIZE") {
                            if reported_size == 0 {
                                format!("* {seq} FETCH (UID {uid})\r\n{tag} OK fetch completed\r\n")
                            } else {
                                format!(
                                    "* {seq} FETCH (UID {uid} RFC822.SIZE {reported_size})\r\n{tag} OK fetch completed\r\n"
                                )
                            }
                        } else {
                            let message = if uid == 1 + uid_shift {
                                &look_alike
                            } else {
                                &bir
                            };
                            let (section, content) = if upper.contains("HEADER.FIELDS") {
                                ("BODY[HEADER.FIELDS (FROM)]", header_of(message))
                            } else {
                                ("BODY[]", message.clone())
                            };
                            format!(
                                "* {seq} FETCH (UID {uid} {section} {{{}}}\r\n{})\r\n{tag} OK fetch completed\r\n",
                                content.len(),
                                content
                            )
                        }
                    } else if upper.contains(" LOGOUT") {
                        format!("* BYE logging out\r\n{tag} OK logout completed\r\n")
                    } else {
                        format!("{tag} OK completed\r\n")
                    };
                    let _ = tls.write_all(answer.as_bytes());
                    let _ = tls.flush();
                    if upper.contains(" LOGOUT") {
                        break;
                    }
                }
            }
        });
        (port, commands)
    }

    /// A loopback server that refuses every app password except one fixture password. It never records the
    /// password; only whether each login was accepted, so the real fetch path proves its credential order.
    type LoginMatrixServer = (
        u16,
        std::sync::Arc<std::sync::Mutex<Vec<bool>>>,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    );

    fn local_imap_login_matrix_server(
        identity: native_tls::Identity,
        accepted_password: String,
        refuse_with_no: bool,
    ) -> LoginMatrixServer {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let outcomes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let commands = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let outcomes_thread = outcomes.clone();
        let commands_thread = commands.clone();
        std::thread::spawn(move || {
            let acceptor = native_tls::TlsAcceptor::new(identity).unwrap();
            for _ in 0..2 {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(mut tls) = acceptor.accept(stream) else {
                    return;
                };
                use std::io::Write;
                let _ = tls.write_all(b"* OK local IMAP test server ready\r\n");
                let _ = tls.flush();
                loop {
                    let line = read_imap_line(&mut tls);
                    if line.trim().is_empty() {
                        break;
                    }
                    let tag = line.split_whitespace().next().unwrap_or("a").to_string();
                    let upper = line.to_ascii_uppercase();
                    if upper.contains(" LOGIN ") {
                        commands_thread
                            .lock()
                            .unwrap()
                            .push(format!("{tag} LOGIN <redacted>\r\n"));
                        let accepted = line.contains(accepted_password.as_str());
                        outcomes_thread.lock().unwrap().push(accepted);
                        if !accepted {
                            if refuse_with_no {
                                let _ =
                                    tls.write_all(format!("{tag} NO login refused\r\n").as_bytes());
                                let _ = tls.flush();
                            }
                            break;
                        }
                        let _ = tls.write_all(format!("{tag} OK login completed\r\n").as_bytes());
                    } else {
                        commands_thread.lock().unwrap().push(line.clone());
                        let answer = if upper.contains(" EXAMINE ") {
                            format!(
                                "* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n* 0 EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 123] uid validity\r\n{tag} OK [READ-ONLY] examine completed\r\n"
                            )
                        } else if upper.contains(" UID SEARCH ") {
                            format!("* SEARCH\r\n{tag} OK search completed\r\n")
                        } else if upper.contains(" LOGOUT") {
                            format!("* BYE logging out\r\n{tag} OK logout completed\r\n")
                        } else {
                            format!("{tag} OK completed\r\n")
                        };
                        let _ = tls.write_all(answer.as_bytes());
                    }
                    let _ = tls.flush();
                    if upper.contains(" LOGOUT") {
                        break;
                    }
                }
            }
        });
        (port, outcomes, commands)
    }

    /// #611 through the real mail-check path: the newest verified credential is tried first; when the
    /// server refuses it, the next stored credential is tried and the check stops at the first login.
    #[test]
    fn the_mail_check_tries_verified_credentials_in_order_and_stops_at_the_first_login() {
        let correct_password = "correct-fixture-password".to_string();
        let (connector, identity) = local_tls();
        let (port, outcomes, commands) =
            local_imap_login_matrix_server(identity, correct_password.clone(), true);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));

        let mut first = probe_profile(port);
        first.full_name = "Alejandro".to_string();
        first.imap_app_password = Some("refused-fixture-password".to_string());
        let first_key = first.ensure_imap_app_password_credential_key().unwrap();
        first.mark_imap_app_password_verified(
            &first_key,
            chrono::DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        );
        first.email_tracking_enabled = true;

        let mut second = probe_profile(port);
        second.full_name = "Jane".to_string();
        second.tin.segment2 = "124".to_string();
        second.imap_app_password = Some(correct_password);
        let second_key = second.ensure_imap_app_password_credential_key().unwrap();
        second.mark_imap_app_password_verified(
            &second_key,
            chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        );
        second.email_tracking_enabled = true;

        let database = Database::open_ephemeral().unwrap();
        database.save_profile(first.clone()).unwrap();
        database.save_profile(second.clone()).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let result = fetch_and_process_emails_until(&first, db, &|| false, day("2026-11-01"));
        for _ in 0..80 {
            if outcomes.lock().unwrap().len() >= 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(*outcomes.lock().unwrap(), [false, true], "{result:?}");
        assert!(result.is_ok(), "{result:?}");
        let transcript = commands.lock().unwrap().join("");
        assert!(!transcript.contains("refused-fixture-password"));
        assert!(!transcript.contains("correct-fixture-password"));
    }

    /// The exact sender rule rejects ambiguous or look-alike headers before a body can be opened.
    #[test]
    fn the_exact_from_rule_rejects_multiple_group_subdomain_and_display_name_look_alikes() {
        let bir = "ebirforms-noreply@bir.gov.ph";
        assert!(exact_bir_sender_header(
            format!("From: BIR <{bir}>\r\n\r\n").as_bytes()
        ));
        assert!(exact_bir_sender_header(
            format!("from: BIR <{}>\r\n\r\n", bir.to_ascii_uppercase()).as_bytes()
        ));
        for header in [
            format!("From: x@evil.example\r\nFrom: BIR <{bir}>\r\n\r\n"),
            format!("From: BIR <{bir}>\r\nFrom: x@evil.example\r\n\r\n"),
            format!("From: Group:{bir};\r\n\r\n"),
            format!("From: BIR <{bir}>, x@evil.example\r\n\r\n"),
            "From: BIR <anything@sub.bir.gov.ph>\r\n\r\n".to_string(),
            format!("From: \"{bir}\" <x@evil.example>\r\n\r\n"),
            format!("From: x@evil.example\r\nSender: BIR <{bir}>\r\n\r\n"),
            format!("From: x@evil.example\r\nReply-To: BIR <{bir}>\r\n\r\n"),
        ] {
            assert!(
                !exact_bir_sender_header(header.as_bytes()),
                "ambiguous or look-alike header accepted"
            );
        }
        assert!(exact_bir_sender_header(
            format!(
                "Sender: x@evil.example\r\nReply-To: x@evil.example\r\nFrom: BIR <{bir}>\r\n\r\n"
            )
            .as_bytes()
        ));
        assert!(!exact_bir_sender_header("Frééé: x\r\n\r\n".as_bytes()));
    }

    /// A network failure is not a server refusal: the check stops instead of trying the next password.
    #[test]
    fn a_network_login_failure_does_not_try_the_next_credential() {
        let correct_password = "correct-fixture-password".to_string();
        let (connector, identity) = local_tls();
        let (port, outcomes, _) =
            local_imap_login_matrix_server(identity, correct_password.clone(), false);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));

        let mut first = probe_profile(port);
        first.full_name = "Alejandro".to_string();
        first.imap_app_password = Some("dropped-fixture-password".to_string());
        let first_key = first.ensure_imap_app_password_credential_key().unwrap();
        first.mark_imap_app_password_verified(
            &first_key,
            chrono::DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        );
        first.email_tracking_enabled = true;

        let mut second = probe_profile(port);
        second.full_name = "Jane".to_string();
        second.tin.segment2 = "124".to_string();
        second.imap_app_password = Some(correct_password);
        let second_key = second.ensure_imap_app_password_credential_key().unwrap();
        second.mark_imap_app_password_verified(
            &second_key,
            chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        );
        second.email_tracking_enabled = true;

        let database = Database::open_ephemeral().unwrap();
        database.save_profile(first.clone()).unwrap();
        database.save_profile(second).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let result = fetch_and_process_emails_until(&first, db, &|| false, day("2026-11-01"));
        assert!(result.is_err(), "the network failure must stop the check");
        assert_eq!(*outcomes.lock().unwrap(), [false]);
    }

    /// The worker stop flag is honored between stored credentials: a refusal does not start
    /// another network login after the worker has been asked to stop.
    #[test]
    fn the_check_stops_between_credentials() {
        let correct_password = "correct-fixture-password".to_string();
        let (connector, identity) = local_tls();
        let (port, outcomes, _) =
            local_imap_login_matrix_server(identity, correct_password.clone(), true);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));

        let mut first = probe_profile(port);
        first.imap_app_password = Some("refused-fixture-password".to_string());
        let first_key = first.ensure_imap_app_password_credential_key().unwrap();
        first.mark_imap_app_password_verified(&first_key, chrono::Utc::now());
        first.email_tracking_enabled = true;
        let mut second = probe_profile(port);
        second.tin.segment2 = "124".to_string();
        second.imap_app_password = Some(correct_password);
        let second_key = second.ensure_imap_app_password_credential_key().unwrap();
        second.mark_imap_app_password_verified(&second_key, chrono::Utc::now());
        second.email_tracking_enabled = true;

        let database = Database::open_ephemeral().unwrap();
        database.save_profile(first.clone()).unwrap();
        database.save_profile(second.clone()).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let stop = || calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0;
        let result = fetch_with_resolved_profiles(&[first, second], db, &stop, day("2026-11-01"));
        assert!(result.is_err(), "stop must end the credential loop");
        assert_eq!(*outcomes.lock().unwrap(), [false]);
    }

    fn verified_probe_profile(port: u16, database: &Database) -> TaxpayerProfile {
        let mut profile = probe_profile(port);
        profile.tin.segment2 = format!(
            "{:03}",
            200 + database
                .list_profiles()
                .map(|profiles| profiles.len())
                .unwrap_or(0)
        );
        profile.email_tracking_enabled = true;
        let key = profile.ensure_imap_app_password_credential_key().unwrap();
        profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
        database.save_profile(profile.clone()).unwrap();
        profile
    }

    /// An unverified app password is never used as the caller's own fallback.
    #[test]
    fn an_unverified_credential_is_not_used_even_for_the_calling_profile() {
        let correct_password = "correct-fixture-password".to_string();
        let (connector, identity) = local_tls();
        let (port, outcomes, _) =
            local_imap_login_matrix_server(identity, correct_password.clone(), true);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let mut profile = probe_profile(port);
        profile.email_tracking_enabled = true;
        profile.imap_app_password = Some(correct_password);
        let database = Database::open_ephemeral().unwrap();
        database.save_profile(profile.clone()).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let result = fetch_and_process_emails_until(&profile, db, &|| false, day("2026-11-01"));
        assert!(
            result.is_err(),
            "an unverified credential must not be tried"
        );
        assert!(outcomes.lock().unwrap().is_empty());
    }

    /// A verified credential whose tracking switch is off is never forced back on or used.
    #[test]
    fn tracking_off_is_not_forced_on_and_the_credential_is_not_used() {
        let correct_password = "correct-fixture-password".to_string();
        let (connector, identity) = local_tls();
        let (port, outcomes, _) =
            local_imap_login_matrix_server(identity, correct_password.clone(), true);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let mut profile = probe_profile(port);
        profile.email_tracking_enabled = false;
        profile.imap_app_password = Some(correct_password);
        let key = profile.ensure_imap_app_password_credential_key().unwrap();
        profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
        let database = Database::open_ephemeral().unwrap();
        database.save_profile(profile.clone()).unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let result =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"));
        assert!(result.unwrap().is_empty(), "tracking off is a no-op");
        assert!(outcomes.lock().unwrap().is_empty());
        assert!(
            !db.lock()
                .unwrap()
                .list_profiles()
                .unwrap()
                .first()
                .unwrap()
                .email_tracking_enabled
        );
    }

    /// #604: the real IMAP fetch path reads headers first. A display-name look-alike is never opened; the exact
    /// BIR address is the only message whose body is fetched, with PEEK in both stages.
    #[test]
    fn the_fetch_reads_a_body_only_for_the_exact_bir_sender() {
        let (connector, identity) = local_tls();
        let file = "00012345300000-1601Cv2018-102026#filer@example.com#.xml";
        let at = chrono::DateTime::parse_from_rfc3339("2026-11-13T07:13:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let template = crate::mock_bir::receipt_eml(file, at);
        let template = template.replacen(
            &format!("From: Mock BIR <{}>", crate::mock_bir::MOCK_SENDER),
            "From: BIR <ebirforms-noreply@bir.gov.ph>",
            1,
        );
        let look_alike = template.replacen(
            "From: BIR <ebirforms-noreply@bir.gov.ph>",
            "From: \"ebirforms-noreply@bir.gov.ph\" <someone@example.com>",
            1,
        );
        let (port, commands) = local_imap_fetch_server(identity, look_alike, template);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let database = Database::open_ephemeral().unwrap();
        let profile = verified_probe_profile(port, &database);
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let result = fetch_and_process_emails_until(&profile, db, &|| false, day("2026-11-01"));
        let receipts =
            result.unwrap_or_else(|error| panic!("the local fetch must complete: {error:?}"));
        assert_eq!(receipts.len(), 1, "the exact BIR message is read");
        for _ in 0..80 {
            if commands
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.contains("LOGOUT"))
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let commands = commands.lock().unwrap();
        let transcript = commands.join("");
        assert!(transcript.contains("EXAMINE"), "{transcript}");
        let fetches: Vec<&String> = commands
            .iter()
            .filter(|line| line.to_ascii_uppercase().contains(" FETCH "))
            .collect();
        assert_eq!(fetches.len(), 5, "{transcript}");
        let header_one = fetches.iter().position(|line| {
            line.contains("UID FETCH 1") && line.contains("BODY.PEEK[HEADER.FIELDS")
        });
        let header_two = fetches.iter().position(|line| {
            line.contains("UID FETCH 2") && line.contains("BODY.PEEK[HEADER.FIELDS")
        });
        let body_two = fetches
            .iter()
            .position(|line| line.contains("UID FETCH 2") && line.contains("BODY.PEEK[]"));
        assert!(header_one.is_some(), "{transcript}");
        assert!(header_two.is_some(), "{transcript}");
        assert!(
            body_two.is_some_and(|body| header_two.is_some_and(|header| header < body)),
            "only the exact sender's body is opened, after its header: {transcript}"
        );
        assert!(
            !fetches
                .iter()
                .any(|line| line.contains("UID FETCH 1") && line.contains("BODY.PEEK[]")),
            "the display-name look-alike's body is never opened: {transcript}"
        );
    }

    fn exact_bir_fixture_unauthenticated() -> (String, String) {
        let file = "00012345300000-1601Cv2018-102026#filer@example.com#.xml";
        let at = chrono::DateTime::parse_from_rfc3339("2026-11-13T07:13:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let template = crate::mock_bir::receipt_eml(file, at).replacen(
            &format!("From: Mock BIR <{}>", crate::mock_bir::MOCK_SENDER),
            "From: BIR <ebirforms-noreply@bir.gov.ph>",
            1,
        );
        let look_alike = template.replacen(
            "From: BIR <ebirforms-noreply@bir.gov.ph>",
            "From: \"ebirforms-noreply@bir.gov.ph\" <someone@example.com>",
            1,
        );
        (look_alike, template)
    }

    fn exact_bir_fixture() -> (String, String) {
        let (look_alike, template) = exact_bir_fixture_unauthenticated();
        (look_alike, with_gmail_authentication_pass(&template))
    }

    fn with_gmail_authentication_pass(message: &str) -> String {
        format!(
            "Authentication-Results: mx.google.com; dkim=pass header.d=bir.gov.ph; spf=pass smtp.mailfrom=bir.gov.ph; dmarc=pass header.from=bir.gov.ph\r\n{message}"
        )
    }

    #[test]
    fn a_message_above_the_size_cap_is_never_opened() {
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture();
        let (port, commands) =
            local_imap_fetch_server_sized(identity, look_alike, bir, MAX_RECEIPT_EMAIL_BYTES + 1);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let database = Database::open_ephemeral().unwrap();
        let profile = verified_probe_profile(port, &database);
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("oversize mail is skipped, not a fetch failure");
        assert!(receipts.is_empty());
        let transcript = commands.lock().unwrap().join("");
        assert!(transcript.contains("RFC822.SIZE"), "{transcript}");
        assert!(!transcript.contains("HEADER.FIELDS"), "{transcript}");
        assert!(!transcript.contains("BODY.PEEK[]"), "{transcript}");
        assert_eq!(
            db.lock()
                .unwrap()
                .receipt_mail_skip_counts("inbox@example.test")
                .unwrap(),
            (2, 0)
        );
    }

    #[test]
    fn a_message_without_a_size_is_never_opened_and_is_counted() {
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture();
        let (port, commands) = local_imap_fetch_server_sized(identity, look_alike, bir, 0);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let database = Database::open_ephemeral().unwrap();
        let profile = verified_probe_profile(port, &database);
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("unknown-size mail is skipped, not a fetch failure");
        assert!(receipts.is_empty());
        let transcript = commands.lock().unwrap().join("");
        assert!(transcript.contains("RFC822.SIZE"), "{transcript}");
        assert!(!transcript.contains("HEADER.FIELDS"), "{transcript}");
        assert!(!transcript.contains("BODY.PEEK[]"), "{transcript}");
        assert_eq!(
            db.lock()
                .unwrap()
                .receipt_mail_skip_counts("inbox@example.test")
                .unwrap(),
            (0, 2)
        );
    }

    /// Through the real poll: a receipt stored before its return is Submitted is
    /// re-evaluated from the database on the next poll without downloading the body again.
    #[test]
    fn a_receipt_arriving_before_submission_confirms_on_a_later_poll() {
        use crate::db::Claim1601CSubmissionResult;
        use crate::forms::FilingStatus;
        use crate::forms::form_1601c::Form1601CDraft;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, bir_template) = exact_bir_fixture();
        let (port, commands) = local_imap_fetch_server(identity, look_alike, bir_template.clone());
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = {
            let guard = db.lock().unwrap();
            let mut profile = probe_profile(port);
            profile.email_tracking_enabled = true;
            let key = profile.ensure_imap_app_password_credential_key().unwrap();
            profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
            guard.save_profile(profile.clone()).unwrap();
            profile
        };
        let first =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the first local fetch completes");
        assert_eq!(first.len(), 1);

        let mut draft = Form1601CDraft::new_from_profile(&profile, 2026, 10);
        draft.is_amended = false;
        draft.any_taxes_withheld = false;
        draft.category_of_agent = "P".to_string();
        draft.compute();
        {
            let guard = db.lock().unwrap();
            guard.save_1601c_draft(&draft).unwrap();
            draft.transition_to_queued().unwrap();
            guard.save_queued_1601c_draft(&draft).unwrap();
            let claim = guard
                .claim_queued_1601c_submission(
                    &draft.tin,
                    draft.taxable_year,
                    draft.month,
                    &draft.queued_submission_fingerprint,
                    &draft.next_retry_at,
                    0,
                )
                .unwrap();
            let Claim1601CSubmissionResult::Claimed {
                draft: mut claimed,
                token,
            } = claim
            else {
                panic!("expected a claim");
            };
            claimed.transition_to_submitted(draft.default_submission_filename(), false);
            guard
                .finish_claimed_1601c_submission(&claimed, &token)
                .unwrap();
            let mut stored = guard
                .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
                .unwrap()
                .unwrap();
            stored
                .queue_authorization
                .as_mut()
                .expect("queued fixture records authorization")
                .authorized_at = "2026-11-13T07:00:00Z".to_string();
            stored.submitted_at = Some("2026-11-13T07:05:00Z".to_string());
            let json = serde_json::to_string(&stored).unwrap();
            guard
                .conn
                .execute(
                    "UPDATE form_drafts SET data_json = ?1
                     WHERE tin = ?2 AND form_code = '1601C' AND taxable_year = ?3 AND quarter = ?4",
                    rusqlite::params![
                        json,
                        stored.tin,
                        i64::from(stored.taxable_year),
                        i64::from(stored.month)
                    ],
                )
                .unwrap();
        }

        let second =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the second local fetch completes");
        assert!(second.is_empty());
        let transcript = commands.lock().unwrap().join("");
        assert_eq!(
            transcript.matches("BODY.PEEK[]").count(),
            1,
            "the second poll uses the stored receipt: {transcript}"
        );
        let confirmed = db
            .lock()
            .unwrap()
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
    }

    #[test]
    fn a_stored_receipt_mail_message_is_not_downloaded_again() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        for round in 0..2 {
            let (connector, identity) = local_tls();
            let (look_alike, bir) = exact_bir_fixture();
            let (port, commands) = local_imap_fetch_server(identity, look_alike, bir);
            TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
            let profile = {
                let guard = db.lock().unwrap();
                verified_probe_profile(port, &guard)
            };
            let receipts =
                fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                    .expect("the local fetch completes");
            let _ = receipts;
            let transcript = commands.lock().unwrap().join("");
            let bodies = transcript.matches("BODY.PEEK[]").count();
            if round == 0 {
                assert_eq!(
                    bodies, 1,
                    "first poll downloads the exact body: {transcript}"
                );
            } else {
                assert_eq!(
                    bodies, 0,
                    "second poll must not download it again: {transcript}"
                );
                assert!(!transcript.contains("UID FETCH 2"), "{transcript}");
            }
        }
    }

    fn poll_unverified_fixture_once(db: &std::sync::Arc<std::sync::Mutex<Database>>) -> String {
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture_unauthenticated();
        let (port, commands) = local_imap_fetch_server(identity, look_alike, bir);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = {
            let guard = db.lock().unwrap();
            verified_probe_profile(port, &guard)
        };
        let _ = fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
            .expect("the local fetch completes");
        commands.lock().unwrap().join("")
    }

    fn force_receipt_mail_recheck_state(
        db: &std::sync::Arc<std::sync::Mutex<Database>>,
        recheck_count: i64,
        last_body_read_at: &str,
        auth_rule_version: i64,
    ) {
        db.lock()
            .unwrap()
            .conn
            .execute(
                "UPDATE receipt_mail_messages
                 SET recheck_count = ?1, last_body_read_at = ?2, auth_rule_version = ?3",
                rusqlite::params![recheck_count, last_body_read_at, auth_rule_version],
            )
            .unwrap();
    }

    #[test]
    fn a_stored_unverified_mail_is_not_downloaded_on_every_poll() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        for round in 0..3 {
            let transcript = poll_unverified_fixture_once(&db);
            let expected = usize::from(round == 0);
            assert_eq!(
                transcript.matches("BODY.PEEK[]").count(),
                expected,
                "round {round}: three immediate polls download the stored unverified mail once: {transcript}"
            );
        }
    }

    #[test]
    fn a_stored_unverified_mail_can_be_read_again_after_an_hour() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let first = poll_unverified_fixture_once(&db);
        assert_eq!(first.matches("BODY.PEEK[]").count(), 1, "{first}");
        let two_hours_ago = (chrono::Utc::now() - chrono::Duration::hours(2)).to_rfc3339();
        force_receipt_mail_recheck_state(
            &db,
            0,
            &two_hours_ago,
            i64::from(crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION),
        );
        let second = poll_unverified_fixture_once(&db);
        assert_eq!(
            second.matches("BODY.PEEK[]").count(),
            1,
            "the hourly backoff permits this re-read: {second}"
        );
    }

    #[test]
    fn a_stored_unverified_mail_stops_at_the_recheck_cap() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let first = poll_unverified_fixture_once(&db);
        assert_eq!(first.matches("BODY.PEEK[]").count(), 1, "{first}");
        let two_hours_ago = (chrono::Utc::now() - chrono::Duration::hours(2)).to_rfc3339();
        force_receipt_mail_recheck_state(
            &db,
            MAX_UNVERIFIED_RECEIPT_MAIL_RECHECKS,
            &two_hours_ago,
            i64::from(crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION),
        );
        let second = poll_unverified_fixture_once(&db);
        assert_eq!(
            second.matches("BODY.PEEK[]").count(),
            0,
            "the cap stops ordinary re-reads even after an hour: {second}"
        );
    }

    #[test]
    fn an_authentication_rule_version_change_allows_one_upgrade_reread() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let first = poll_unverified_fixture_once(&db);
        assert_eq!(first.matches("BODY.PEEK[]").count(), 1, "{first}");
        force_receipt_mail_recheck_state(
            &db,
            MAX_UNVERIFIED_RECEIPT_MAIL_RECHECKS,
            &chrono::Utc::now().to_rfc3339(),
            i64::from(crate::receipt_auth::RECEIPT_AUTHENTICATION_RULE_VERSION) - 1,
        );
        let second = poll_unverified_fixture_once(&db);
        assert_eq!(
            second.matches("BODY.PEEK[]").count(),
            1,
            "an older rule version overrides the ordinary backoff once: {second}"
        );
    }

    #[test]
    fn the_same_unverified_message_id_keeps_its_backoff_under_a_new_uid() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (look_alike, bir) = exact_bir_fixture_unauthenticated();
        for (round, shift) in [(0, 0), (1, 2)] {
            let (connector, identity) = local_tls();
            let (port, commands) = local_imap_fetch_server_shifted(
                identity,
                look_alike.clone(),
                bir.clone(),
                100,
                shift,
            );
            TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
            let profile = {
                let guard = db.lock().unwrap();
                verified_probe_profile(port, &guard)
            };
            let _ =
                fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                    .expect("the local fetch completes");
            let transcript = commands.lock().unwrap().join("");
            assert_eq!(
                transcript.matches("BODY.PEEK[]").count(),
                usize::from(round == 0),
                "round {round}: a UID change does not reset the unverified mail's backoff: {transcript}"
            );
        }
    }

    #[test]
    fn the_same_message_id_is_not_downloaded_again_under_a_new_uid() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (look_alike, bir) = exact_bir_fixture();
        for (round, shift) in [(0, 0), (1, 2)] {
            let (connector, identity) = local_tls();
            let (port, commands) = local_imap_fetch_server_shifted(
                identity,
                look_alike.clone(),
                bir.clone(),
                100,
                shift,
            );
            TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
            let profile = {
                let guard = db.lock().unwrap();
                verified_probe_profile(port, &guard)
            };
            let receipts =
                fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                    .expect("the local fetch completes");
            let transcript = commands.lock().unwrap().join("");
            let bodies = transcript.matches("BODY.PEEK[]").count();
            if round == 0 {
                assert_eq!(receipts.len(), 1);
                assert_eq!(bodies, 1, "first poll downloads the body: {transcript}");
            } else {
                assert!(receipts.is_empty());
                assert_eq!(
                    bodies, 0,
                    "same Message-ID is not opened again: {transcript}"
                );
            }
        }
    }

    fn verified_fetch_profile(
        port: u16,
        db: &std::sync::Arc<std::sync::Mutex<Database>>,
    ) -> TaxpayerProfile {
        let guard = db.lock().unwrap();
        let mut profile = probe_profile(port);
        profile.email_tracking_enabled = true;
        let key = profile.ensure_imap_app_password_credential_key().unwrap();
        profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
        guard.save_profile(profile.clone()).unwrap();
        profile
    }

    fn submit_1601c_for_authentication_test(
        db: &std::sync::Arc<std::sync::Mutex<Database>>,
        profile: &TaxpayerProfile,
    ) -> crate::forms::form_1601c::Form1601CDraft {
        use crate::db::Claim1601CSubmissionResult;
        use crate::forms::form_1601c::Form1601CDraft;

        let mut draft = Form1601CDraft::new_from_profile(profile, 2026, 10);
        draft.is_amended = false;
        draft.any_taxes_withheld = false;
        draft.category_of_agent = "P".to_string();
        draft.compute();
        let guard = db.lock().unwrap();
        guard.save_1601c_draft(&draft).unwrap();
        draft.transition_to_queued().unwrap();
        guard.save_queued_1601c_draft(&draft).unwrap();
        let claim = guard
            .claim_queued_1601c_submission(
                &draft.tin,
                draft.taxable_year,
                draft.month,
                &draft.queued_submission_fingerprint,
                &draft.next_retry_at,
                0,
            )
            .unwrap();
        let Claim1601CSubmissionResult::Claimed {
            draft: mut claimed,
            token,
        } = claim
        else {
            panic!("expected a claim");
        };
        claimed.transition_to_submitted(draft.default_submission_filename(), false);
        guard
            .finish_claimed_1601c_submission(&claimed, &token)
            .unwrap();
        let mut stored = guard
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        stored
            .queue_authorization
            .as_mut()
            .expect("queued fixture records authorization")
            .authorized_at = "2026-11-13T07:00:00Z".to_string();
        stored.submitted_at = Some("2026-11-13T07:05:00Z".to_string());
        let json = serde_json::to_string(&stored).unwrap();
        guard
            .conn
            .execute(
                "UPDATE form_drafts SET data_json = ?1
                 WHERE tin = ?2 AND form_code = '1601C' AND taxable_year = ?3 AND quarter = ?4",
                rusqlite::params![
                    json,
                    stored.tin,
                    i64::from(stored.taxable_year),
                    i64::from(stored.month)
                ],
            )
            .unwrap();
        drop(guard);
        stored
    }

    /// Through the real poll: the right From and the right body are not enough. A mail
    /// without a trusted provider pass is stored as evidence but never confirms.
    #[test]
    fn a_forged_receipt_without_trusted_pass_is_stored_but_does_not_confirm() {
        use crate::forms::FilingStatus;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, forged) = exact_bir_fixture_unauthenticated();
        let (port, _) = local_imap_fetch_server(identity, look_alike, forged);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);
        let draft = submit_1601c_for_authentication_test(&db, &profile);

        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the forged local fetch completes");
        assert_eq!(receipts.len(), 1, "the forged receipt is kept as evidence");
        let guard = db.lock().unwrap();
        let stored = guard
            .get_submission_receipts_by_filename("00012345300000-1601Cv2018-102026.xml")
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let verdict = stored.authentication.clone().unwrap_or_default();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(&verdict),
            crate::receipt_auth::Authenticity::NoEvidence
        );
        let draft = guard
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Submitted);
        assert!(draft.receipt_id.is_none());
    }

    /// Through the real poll: a top-most Gmail-shaped provider header with DMARC pass
    /// is enough for the same stored receipt to confirm.
    #[test]
    fn a_gmail_dmarc_pass_receipt_confirms_through_the_poll() {
        use crate::forms::FilingStatus;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture();
        let (port, _) = local_imap_fetch_server(identity, look_alike, bir);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);
        let draft = submit_1601c_for_authentication_test(&db, &profile);

        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the authenticated local fetch completes");
        assert_eq!(receipts.len(), 1);
        let guard = db.lock().unwrap();
        let stored = guard
            .get_submission_receipts_by_filename("00012345300000-1601Cv2018-102026.xml")
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let verdict = stored.authentication.clone().unwrap_or_default();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(&verdict),
            crate::receipt_auth::Authenticity::Verified
        );
        let draft = guard
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Confirmed);
        assert_eq!(draft.receipt_id, stored.id);
    }

    /// Through the real poll: a sender-supplied lower Authentication-Results pass is
    /// ignored even when it impersonates Gmail; the top-most untrusted header decides nothing.
    #[test]
    fn a_lower_forged_authentication_results_pass_does_not_confirm_through_the_poll() {
        use crate::forms::FilingStatus;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, base) = exact_bir_fixture_unauthenticated();
        let forged_lower = format!(
            "Authentication-Results: attacker.example; dmarc=fail header.from=bir.gov.ph\r\nAuthentication-Results: mx.google.com; dmarc=pass header.from=bir.gov.ph\r\n{base}"
        );
        let (port, _) = local_imap_fetch_server(identity, look_alike, forged_lower);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);
        let draft = submit_1601c_for_authentication_test(&db, &profile);

        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the lower-forgery local fetch completes");
        assert_eq!(receipts.len(), 1);
        let guard = db.lock().unwrap();
        let stored = guard
            .get_submission_receipts_by_filename("00012345300000-1601Cv2018-102026.xml")
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let verdict = stored.authentication.clone().unwrap_or_default();
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(&verdict),
            crate::receipt_auth::Authenticity::NoEvidence
        );
        let draft = guard
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Submitted);
    }

    /// Through the real poll: a provider the host mapping does not know gives no
    /// trusted evidence, even when its top-most header is physically first.
    #[test]
    fn an_unknown_provider_receipt_has_no_evidence_through_the_poll() {
        use crate::forms::FilingStatus;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, base) = exact_bir_fixture_unauthenticated();
        let unknown_provider = format!(
            "Authentication-Results: unknown.example; dkim=pass header.d=bir.gov.ph; dmarc=pass header.from=bir.gov.ph\r\n{base}"
        );
        let (port, _) = local_imap_fetch_server(identity, look_alike, unknown_provider);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);
        let draft = submit_1601c_for_authentication_test(&db, &profile);

        let receipts =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the unknown-provider local fetch completes");
        assert_eq!(receipts.len(), 1);
        let guard = db.lock().unwrap();
        let stored = guard
            .get_submission_receipts_by_filename("00012345300000-1601Cv2018-102026.xml")
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let verdict = stored.authentication.clone().unwrap_or_default();
        assert!(!verdict.trusted_header);
        assert_eq!(
            crate::receipt_auth::receipt_is_authenticated(&verdict),
            crate::receipt_auth::Authenticity::NoEvidence
        );
        let draft = guard
            .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
            .unwrap()
            .unwrap();
        assert_eq!(draft.status, FilingStatus::Submitted);
    }

    fn stored_receipt_count(db: &std::sync::Arc<std::sync::Mutex<Database>>) -> i64 {
        db.lock()
            .unwrap()
            .conn
            .query_row("SELECT COUNT(*) FROM submission_receipts", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    /// Through the real poll: metadata pointing at a receipt row that is gone must not
    /// swallow the mail; the stale key is forgotten and the body is stored again.
    #[test]
    fn a_stored_uid_whose_receipt_row_is_gone_is_downloaded_again() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture();
        let (port, commands) = local_imap_fetch_server(identity, look_alike, bir);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);

        let first =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the first local fetch completes");
        assert_eq!(first.len(), 1);
        db.lock()
            .unwrap()
            .conn
            .execute("DELETE FROM submission_receipts", [])
            .unwrap();

        let second =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the second local fetch completes");
        assert_eq!(second.len(), 1);
        let transcript = commands.lock().unwrap().join("");
        assert_eq!(
            transcript.matches("BODY.PEEK[]").count(),
            2,
            "the missing receipt row lets the poll open the same mail again: {transcript}"
        );
        assert_eq!(stored_receipt_count(&db), 1);
    }

    /// Through the real poll: deleting and re-adding a profile does not strand its mailbox.
    #[test]
    fn deleting_and_readding_a_profile_lets_its_receipt_mail_return() {
        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let (connector, identity) = local_tls();
        let (look_alike, bir) = exact_bir_fixture();
        let (port, commands) = local_imap_fetch_server(identity, look_alike, bir);
        TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
        let profile = verified_fetch_profile(port, &db);

        let first =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the first local fetch completes");
        assert_eq!(first.len(), 1);
        db.lock()
            .unwrap()
            .delete_profile(&profile.tin.full())
            .unwrap();
        assert_eq!(stored_receipt_count(&db), 0);
        {
            let guard = db.lock().unwrap();
            guard.save_profile(profile.clone()).unwrap();
        }

        let second =
            fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                .expect("the re-added profile's local fetch completes");
        assert_eq!(second.len(), 1);
        let transcript = commands.lock().unwrap().join("");
        assert_eq!(
            transcript.matches("BODY.PEEK[]").count(),
            2,
            "the re-added mailbox is read again: {transcript}"
        );
        assert_eq!(stored_receipt_count(&db), 1);
    }

    /// #860 boxes 1 and 7 through the real poll: the original's mail and the amendment's
    /// mail arrive as two different mails in two polls; each is its own stored row with its
    /// own date, nothing is overwritten, and the amendment's receipt confirms the amended
    /// generation.
    #[test]
    fn two_receipt_mails_for_one_filing_arrive_through_the_poll_as_two_rows() {
        use crate::db::Claim1601CSubmissionResult;
        use crate::forms::form_1601c::Form1601CDraft;

        let database = Database::open_ephemeral().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(database));
        let file = "00012345300000-1601Cv2018-102026#filer@example.com#.xml";

        // The mailbox profile exists before anything is filed; each round only re-points
        // its port at that round's fake server. The object itself is kept: its verification
        // and credential key are the ones the poll resolves.
        let mut mailbox = {
            let guard = db.lock().unwrap();
            let mut profile = probe_profile(1);
            profile.email_tracking_enabled = true;
            let key = profile.ensure_imap_app_password_credential_key().unwrap();
            profile.mark_imap_app_password_verified(&key, chrono::Utc::now());
            guard.save_profile(profile.clone()).unwrap();
            profile
        };

        // The return goes out as the original generation.
        let submit = |is_amended: bool, authorized: &str, submitted: &str| {
            let guard = db.lock().unwrap();
            let profile = guard.list_profiles().unwrap().into_iter().next().unwrap();
            let mut draft = Form1601CDraft::new_from_profile(&profile, 2026, 10);
            draft.is_amended = is_amended;
            draft.any_taxes_withheld = false;
            draft.category_of_agent = "P".to_string();
            draft.compute();
            if is_amended {
                guard
                    .conn
                    .execute(
                        "UPDATE form_drafts SET status = 'Draft', data_json = ?1
                         WHERE tin = ?2 AND form_code = '1601C' AND taxable_year = ?3 AND quarter = ?4",
                        rusqlite::params![
                            serde_json::to_string(&draft).unwrap(),
                            draft.tin,
                            i64::from(draft.taxable_year),
                            i64::from(draft.month)
                        ],
                    )
                    .unwrap();
            } else {
                guard.save_1601c_draft(&draft).unwrap();
            }
            draft.transition_to_queued().unwrap();
            guard.save_queued_1601c_draft(&draft).unwrap();
            let claim = guard
                .claim_queued_1601c_submission(
                    &draft.tin,
                    draft.taxable_year,
                    draft.month,
                    &draft.queued_submission_fingerprint,
                    &draft.next_retry_at,
                    0,
                )
                .unwrap();
            let Claim1601CSubmissionResult::Claimed {
                draft: mut claimed,
                token,
            } = claim
            else {
                panic!("expected a claim");
            };
            claimed.transition_to_submitted(draft.default_submission_filename(), false);
            guard
                .finish_claimed_1601c_submission(&claimed, &token)
                .unwrap();
            let mut stored = guard
                .get_1601c_draft(&draft.tin, draft.taxable_year, draft.month)
                .unwrap()
                .unwrap();
            stored
                .queue_authorization
                .as_mut()
                .expect("queued fixture records authorization")
                .authorized_at = authorized.to_string();
            stored.submitted_at = Some(submitted.to_string());
            let json = serde_json::to_string(&stored).unwrap();
            guard
                .conn
                .execute(
                    "UPDATE form_drafts SET data_json = ?1
                     WHERE tin = ?2 AND form_code = '1601C' AND taxable_year = ?3 AND quarter = ?4",
                    rusqlite::params![
                        json,
                        stored.tin,
                        i64::from(stored.taxable_year),
                        i64::from(stored.month)
                    ],
                )
                .unwrap();
        };

        submit(false, "2026-11-13T07:00:00Z", "2026-11-13T07:05:00Z");

        for (round, shift, received) in [
            (0, 0u32, "2026-11-13T07:13:00Z"),
            (1, 10u32, "2026-11-20T07:13:00Z"),
        ] {
            let (connector, identity) = local_tls();
            let at = chrono::DateTime::parse_from_rfc3339(received)
                .unwrap()
                .with_timezone(&chrono::Utc);
            let bir =
                with_gmail_authentication_pass(&crate::mock_bir::receipt_eml(file, at).replacen(
                    &format!("From: Mock BIR <{}>", crate::mock_bir::MOCK_SENDER),
                    "From: BIR <ebirforms-noreply@bir.gov.ph>",
                    1,
                ));
            let look_alike = bir.replacen(
                "From: BIR <ebirforms-noreply@bir.gov.ph>",
                "From: \"ebirforms-noreply@bir.gov.ph\" <someone@example.com>",
                1,
            );
            let (this_port, commands) =
                local_imap_fetch_server_shifted(identity, look_alike, bir, 100, shift);
            TEST_FETCH_TLS_CONNECTOR.with(|slot| *slot.borrow_mut() = Some(connector));
            // Re-point the stored copy at this round's server: data_json carries the port,
            // and the poll reads the profile back from the database.
            mailbox.imap_port = Some(this_port);
            {
                let guard = db.lock().unwrap();
                guard
                    .conn
                    .execute(
                        "UPDATE profiles SET data_json = ?1 WHERE tin = ?2",
                        rusqlite::params![
                            serde_json::to_string(&mailbox).unwrap(),
                            mailbox.tin.full()
                        ],
                    )
                    .unwrap();
            }
            let profile = mailbox.clone();
            let receipts =
                fetch_and_process_emails_until(&profile, db.clone(), &|| false, day("2026-11-01"))
                    .expect("the local fetch completes");
            assert_eq!(
                receipts.len(),
                1,
                "round {round}: the receipt mail is stored"
            );
            let transcript = commands.lock().unwrap().join("");
            assert!(
                transcript.contains("BODY.PEEK[]"),
                "round {round}: the new mail is downloaded exactly once"
            );
            if round == 0 {
                // The original confirmed; now the amendment goes out as a new generation.
                submit(true, "2026-11-19T07:00:00Z", "2026-11-19T07:05:00Z");
            }
        }
        let guard = db.lock().unwrap();
        let filename = "00012345300000-1601Cv2018-102026.xml";
        let rows = guard.get_submission_receipts_by_filename(filename).unwrap();
        assert_eq!(rows.len(), 2, "one stored row per receipt mail");
        let dates: Vec<&str> = rows.iter().map(|row| row.received_date.as_str()).collect();
        assert!(
            dates.contains(&"2026-11-13") && dates.contains(&"2026-11-20"),
            "each receipt keeps its own date: {dates:?}"
        );
        let draft_tin: String = guard
            .conn
            .query_row(
                "SELECT tin FROM form_drafts WHERE form_code = '1601C' LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let confirmed = guard
            .get_1601c_draft(&draft_tin, 2026, 10)
            .unwrap()
            .unwrap();
        assert_eq!(
            confirmed.status,
            crate::forms::FilingStatus::Confirmed,
            "the amendment's receipt confirms the amended generation"
        );
    }
}

#[cfg(test)]
mod external_log_tests {
    #[test]
    fn receipt_parse_error_text_never_reaches_the_log_raw() {
        let detail = super::receipt_parse_error_for_log(
            "parse failed for TIN 1234567890000; write payroll.team@example.com",
        );
        let text = crate::logging::log_text_after(|| {
            tracing::error!("Failed to parse BIR receipt email. Error: {detail}");
        });
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
    }

    #[test]
    fn verify_and_no_profile_error_strings_never_reach_the_log_raw() {
        let error = super::probe_error(
            super::MailProbeFailureKind::ServerNotReached,
            "could not reach payroll.team@example.com for TIN 1234567890000",
        );
        let masked = super::masked_probe_error(error);
        assert!(!masked.to_string().contains("payroll.team@example.com"));
        assert!(!masked.to_string().contains("1234567890000"));
    }

    #[test]
    fn poll_failure_error_text_never_reaches_the_log_raw() {
        let detail = super::poll_failure_error_for_log(
            "poll failed for TIN 1234567890000; write payroll.team@example.com",
        );
        let text = crate::logging::log_text_after(|| {
            tracing::warn!("Email polling failed: {detail}");
        });
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
    }
}
