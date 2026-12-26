//! BIR confirmations cached from the Buwiz account feed: their unmatched
//! list, and the original mail opened as the taxpayer's own record.

use bir_core::account_session::{OwnerKey, SEND_CONTEXT, SendContext};
use bir_core::db::{AccountConfirmation, Database};
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};
use serde_json::{Value, json};

use crate::bir_module::{serialize, with_database, with_reader};

pub const DECLARATIONS: &str = r#"
export interface AccountConfirmationRow {
    id: string;
    tin: string;
    file_name: string | null;
    form_type: string | null;
    period: string | null;
    /** Unix seconds of the BIR's filing time; null when the feed item did not carry it. */
    bir_received_at: number | null;
    /** Unix seconds when the account server received the mail. */
    received_at: number;
    /** Unix seconds when the account server stored the item. */
    stored_at: number;
    size_bytes: number;
    sent_through_share: boolean;
    match_state: "pending" | "matched" | "missing_time" | "unmatched" | "shared";
    receipt_id: number | null;
    raw_fetched: boolean;
}
export function list_account_confirmations(): AccountConfirmationRow[];
/** Fetches the original mail the first time and keeps it on this device. */
export function fetch_account_confirmation(id: string): Promise<{ ready: boolean }>;
/** Opens the original mail already kept on this device. */
export function open_account_confirmation(id: string): void;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("list_account_confirmations", list_account_confirmations)
        .async_function("fetch_account_confirmation", fetch_account_confirmation)
        .function("open_account_confirmation", open_account_confirmation)
}

fn host_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

pub(crate) struct AccountScope {
    pub(crate) server_url: String,
    pub(crate) account_key: String,
    owner: OwnerKey,
    epoch: u64,
}

pub(crate) fn current_scope() -> Result<Option<AccountScope>, HostError> {
    let stored = bir_core::cloud_account::load_stored_account().map_err(host_error)?;
    let Some(stored) = stored else {
        return Ok(None);
    };
    let server_url = stored.server_url.clone();
    let Some(owner) = OwnerKey::of(&stored) else {
        return Err(HostError::new(
            "The stored account's server address could not be read.",
        ));
    };
    Ok(Some(AccountScope {
        server_url,
        account_key: stored.user_id,
        owner,
        epoch: bir_core::session_epoch::current(),
    }))
}

fn session_current(scope: &AccountScope) -> bool {
    let (cached_owner, _) = bir_core::account_session::cache_owner_with_generation();
    cached_owner.as_ref() == Some(&scope.owner) && bir_core::session_epoch::current() == scope.epoch
}

fn confirmation_json(row: &AccountConfirmation) -> Value {
    json!({
        "id": row.id,
        "tin": row.tin,
        "file_name": row.file_name,
        "form_type": row.form_type,
        "period": row.period,
        "bir_received_at": row.bir_received_at,
        "received_at": row.received_at,
        "stored_at": row.stored_at,
        "size_bytes": row.size_bytes,
        "sent_through_share": row.sent_through_share,
        "match_state": row.match_state,
        "receipt_id": row.receipt_id,
        "raw_fetched": row.raw_fetched_at.is_some(),
    })
}

/// The confirmation matched to one stored draft id, for screens that already
/// know the draft. The durable key is host-internal and never leaves Rust.
pub(crate) fn confirmation_for_draft_id(
    db: &Database,
    draft_id: i64,
) -> Result<Option<AccountConfirmation>, HostError> {
    let Some(scope) = current_scope()? else {
        return Ok(None);
    };
    db.account_confirmation_for_return(
        &scope.server_url,
        &scope.account_key,
        &format!("form_draft:{draft_id}"),
    )
    .map_err(host_error)
}

pub(crate) fn confirmation_json_for_draft_id_in_scope(
    db: &Database,
    scope: &AccountScope,
    draft_id: i64,
) -> Result<Value, HostError> {
    Ok(db
        .account_confirmation_for_return(
            &scope.server_url,
            &scope.account_key,
            &format!("form_draft:{draft_id}"),
        )
        .map_err(host_error)?
        .as_ref()
        .map(confirmation_json)
        .unwrap_or(Value::Null))
}

pub(crate) fn confirmation_json_for_draft_id(
    db: &Database,
    draft_id: i64,
) -> Result<Value, HostError> {
    Ok(confirmation_for_draft_id(db, draft_id)?
        .as_ref()
        .map(confirmation_json)
        .unwrap_or(Value::Null))
}

/// The confirmation of the original that an amendment replaced.
pub(crate) fn confirmation_json_for_original(
    db: &Database,
    original: &bir_core::db::AmendmentSnapshot,
) -> Result<Value, HostError> {
    let Some(scope) = current_scope()? else {
        return Ok(Value::Null);
    };
    let row = db
        .account_confirmation_for_original(&scope.server_url, &scope.account_key, original)
        .map_err(host_error)?;
    Ok(row.as_ref().map(confirmation_json).unwrap_or(Value::Null))
}

fn list_account_confirmations(_arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    with_reader(|db| {
        let Some(scope) = current_scope()? else {
            return serialize(&Vec::<Value>::new());
        };
        let rows = db
            .list_unmatched_account_confirmations(&scope.server_url, &scope.account_key)
            .map_err(host_error)?;
        let rows: Vec<Value> = rows.iter().map(confirmation_json).collect();
        serialize(&rows)
    })
}

#[cfg(test)]
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn unix_local(unix: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(unix, 0).map(|time| {
        time.with_timezone(&chrono::Local)
            .format("%-d %B %Y, %I:%M %p")
            .to_string()
    })
}

fn unix_philippine(unix: i64) -> Option<String> {
    let philippines = chrono::FixedOffset::east_opt(8 * 60 * 60)?;
    chrono::DateTime::from_timestamp(unix, 0).map(|time| {
        format!(
            "{} PHT (UTC+8)",
            time.with_timezone(&philippines)
                .format("%-d %B %Y, %I:%M %p")
        )
    })
}

#[cfg(test)]
fn meta_row(label: &str, value: Option<&str>) -> String {
    value
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            format!(
                "<div class=\"meta\"><span>{}</span><strong>{}</strong></div>",
                html_escape(label),
                html_escape(value)
            )
        })
        .unwrap_or_default()
}

#[cfg(test)]
fn confirmation_document(
    row: &AccountConfirmation,
    parts: &bir_core::confirmations::AccountConfirmationEmailParts,
) -> String {
    let subject = parts.subject.as_deref().unwrap_or("BIR confirmation");
    let received = parts
        .date
        .as_deref()
        .and_then(bir_core::receipt::display_email_received_at)
        .or_else(|| unix_local(row.received_at));
    let bir_time = row.bir_received_at.and_then(unix_philippine);
    let body = if let Some(html) = &parts.body_html {
        html.clone()
    } else if parts.body_text.trim().is_empty() {
        "<p>The original email has no readable body.</p>".to_owned()
    } else {
        format!("<pre>{}</pre>", html_escape(&parts.body_text))
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><style>
        :root {{ color-scheme: light; }}
        body {{ margin: 0; background: #f4f4f2; color: #24231f; font: 15px/1.5 system-ui, sans-serif; }}
        main {{ box-sizing: border-box; width: 100%; max-width: 680px; margin: 0 auto; padding: 16px; }}
        section {{ background: white; border: 1px solid #dedbd2; border-radius: 12px; padding: 16px; }}
        h1 {{ font-size: 20px; line-height: 1.25; margin: 0 0 12px; overflow-wrap: anywhere; }}
        .meta {{ display: grid; grid-template-columns: minmax(84px, auto) 1fr; gap: 4px 12px; margin: 4px 0; }}
        .meta span {{ color: #6c6a63; }}
        .meta strong {{ font-weight: 500; overflow-wrap: anywhere; }}
        hr {{ border: 0; border-top: 1px solid #dedbd2; margin: 16px 0; }}
        pre {{ white-space: pre-wrap; overflow-wrap: anywhere; font: inherit; margin: 0; }}
        img {{ max-width: 100%; height: auto; }}
        @media (max-width: 480px) {{ main {{ padding: 8px; }} section {{ border-radius: 0; border-left: 0; border-right: 0; padding: 14px 12px; }} .meta {{ grid-template-columns: 1fr; gap: 0 0; margin: 8px 0; }} }}
        @page{{size:595.28pt 841.89pt;margin:0}}
        </style><style id=\"preview-paper\">@page{{size:595.28pt 841.89pt;margin:0}}html,body{{width:595.28pt;margin:0 auto;padding:0;background:#fff}}body>:not(.sheet){{display:none !important}}.sheet{{position:relative;width:595.28pt;height:840.89pt;box-sizing:border-box;overflow:hidden;background:#fff;padding-top:10pt;break-after:page;page-break-after:always}}.sheet-flow{{height:auto;min-height:840.89pt;overflow:visible}}.sheet>.page{{zoom:1.0000;margin:0 auto;break-after:auto;page-break-after:auto}}@media print{{.sheet-flow{{min-height:0}}}}@media screen{{html{{width:auto !important;background:#5f6368 !important}}body{{background:transparent !important;padding:24px 0 8px !important}}.sheet{{margin:0 auto 32px auto;box-shadow:0 6px 22px rgba(0,0,0,.45)}}}}</style></head><body><div class=\"sheet sheet-flow\" data-preview-label=\"Page 1 of 1\"><div class=\"page page-receipt confirmation-mail\"><main><section><h1>{}</h1>{}{}{}{}{}<hr><article>{}</article></section></main></div></div></body></html>",
        html_escape(subject),
        html_escape(subject),
        meta_row("From", parts.from.as_deref()),
        meta_row("To", parts.to.as_deref()),
        meta_row("Received", received.as_deref()),
        meta_row("File", row.file_name.as_deref()),
        meta_row("BIR filing time", bir_time.as_deref()),
        body
    )
}

static RAW_OPEN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Why the mail of a confirmation cannot be shown.
pub(crate) enum NoMail {
    /// The confirmation is not on this device.
    NotHere,
    /// The account did not give its mail.
    Refused(bir_core::bir_submit::ClientError),
    Other(HostError),
}

impl From<HostError> for NoMail {
    fn from(error: HostError) -> Self {
        NoMail::Other(error)
    }
}

fn raw_download_error(error: &bir_core::bir_submit::ClientError) -> HostError {
    if let bir_core::bir_submit::ClientError::NotATry {
        code,
        wait_until: Some(until),
        ..
    } = error
        && code == "rate_limited"
    {
        return HostError::new(format!(
            "The original email could not be downloaded yet. Try again after {}.",
            until.format("%Y-%m-%d %H:%M UTC")
        ));
    }
    HostError::new("The original email could not be downloaded yet. Try again later.")
}

fn fetch_raw(scope: &AccountScope, id: &str) -> Result<Vec<u8>, NoMail> {
    let submitter = bir_core::relay::account_submitter().map_err(host_error)?;
    let context = SendContext::new(scope.owner.clone(), scope.epoch);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(host_error)?;
    runtime
        .block_on(SEND_CONTEXT.scope(
            context,
            async move { submitter.bir_confirmation_raw(id).await },
        ))
        .map_err(NoMail::Refused)
}

/// What stands over a letter that the BIR did not send.
const TEST_LETTER: &str = "Test letter, not from the BIR";

fn write_confirmation_preview(row: &AccountConfirmation, raw: &[u8]) -> HostResult {
    let parts =
        bir_core::confirmations::parse_account_confirmation_raw(raw).map_err(HostError::new)?;
    let received = parts
        .date
        .as_deref()
        .and_then(bir_core::receipt::display_email_received_at)
        .or_else(|| unix_local(row.received_at));
    let bir_time = row.bir_received_at.and_then(unix_philippine);
    let receipt = bir_sheet::ReceiptPage {
        filename: row.file_name.clone().unwrap_or_default(),
        subject: if row.test {
            TEST_LETTER.to_owned()
        } else {
            parts
                .subject
                .clone()
                .unwrap_or_else(|| "BIR confirmation".to_owned())
        },
        from: parts
            .from_address
            .clone()
            .filter(|_| !row.test)
            .unwrap_or_default(),
        to: parts.to.clone().unwrap_or_default(),
        received_at: bir_time.or_else(|| received.clone()).unwrap_or_default(),
        email_received_at: received,
        authentication_line: None,
        body_text: parts.body_text,
        // Mail shows the same plain text on the screen.
        body_html: None,
    };
    let state = bir_sheet::PrintState::new(
        bir_sheet::CONFIRMATION_SLUG,
        // A letter opened again is a newer request, which brings its window to the front.
        crate::bir_module::next_print_revision(),
        std::collections::BTreeMap::new(),
        Some(receipt),
        false,
    )
    .map_err(host_error)?;
    let key = format!("account-confirmation-{}", row.id);
    crate::hooks::hooks().print_preview_request(
        state,
        if row.test {
            "Test letter"
        } else {
            "BIR confirmation"
        }
        .to_owned(),
        key,
        "confirmation",
    );
    Ok(HostValue::Null)
}

/// A confirmation with its mail: the mail that is on this device, else the
/// account's, which is kept here from then on.
pub(crate) fn confirmation_with_mail(
    scope: &AccountScope,
    id: &str,
) -> Result<(AccountConfirmation, Vec<u8>), NoMail> {
    let session_changed =
        || HostError::new("The account session changed. Open the confirmation again.");
    if !session_current(scope) {
        return Err(session_changed().into());
    }
    let _one_open = RAW_OPEN_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (row, stored_raw) = with_database(|db| {
        let row = db
            .account_confirmation(&scope.server_url, &scope.account_key, id)
            .map_err(host_error)?;
        let raw = db
            .account_confirmation_raw(&scope.server_url, &scope.account_key, id)
            .map_err(host_error)?;
        Ok((row, raw))
    })?;
    let row = row.ok_or(NoMail::NotHere)?;
    if let Some(raw) = stored_raw {
        return Ok((row, raw));
    }
    let fetched = fetch_raw(scope, id)?;
    if !session_current(scope) {
        return Err(session_changed().into());
    }
    with_database(|db| {
        db.store_account_confirmation_raw(&scope.server_url, &scope.account_key, id, &fetched)
            .map_err(host_error)?;
        Ok(())
    })?;
    Ok((row, fetched))
}

fn fetch_confirmation_work(id: String, scope: AccountScope) -> HostResult {
    match confirmation_with_mail(&scope, &id) {
        Ok(_) => Ok(HostObject::new().field("ready", true).into()),
        Err(NoMail::NotHere) => Err(HostError::new("That confirmation is not on this device.")),
        Err(NoMail::Refused(error)) => Err(raw_download_error(&error)),
        Err(NoMail::Other(error)) => Err(error),
    }
}

fn fetch_account_confirmation(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    let id = arguments.string(0)?.to_owned();
    let Some(scope) = current_scope()? else {
        return Err(HostError::new(
            "Sign in to Buwiz before opening a confirmation.",
        ));
    };
    crate::cloud_account::spawn_account("bir-confirmation-fetch", move || {
        fetch_confirmation_work(id, scope)
    })
}

/// Open the stored raw mail on the engine thread, where the preview host lives.
fn open_account_confirmation(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let id = arguments.string(0)?.to_owned();
    let Some(scope) = current_scope()? else {
        return Err(HostError::new(
            "Sign in to Buwiz before opening a confirmation.",
        ));
    };
    if !session_current(&scope) {
        return Err(HostError::new(
            "The account session changed. Open the confirmation again.",
        ));
    }
    let (row, raw) = with_database(|db| {
        let row = db
            .account_confirmation(&scope.server_url, &scope.account_key, &id)
            .map_err(host_error)?
            .ok_or_else(|| HostError::new("That confirmation is not on this device."))?;
        let raw = db
            .account_confirmation_raw(&scope.server_url, &scope.account_key, &id)
            .map_err(host_error)?
            .ok_or_else(|| {
                HostError::new("The original email is not on this device yet. Try again.")
            })?;
        Ok((row, raw))
    })?;
    write_confirmation_preview(&row, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> AccountConfirmation {
        AccountConfirmation {
            server_url: "server".into(),
            account_key: "account".into(),
            id: "confirmation-1".into(),
            profile_id: "profile".into(),
            tin: "12345678900000".into(),
            file_name: Some("12345678900000-1601Cv2018-092026#123456789@buwiz.com#.xml".into()),
            form_type: Some("1601Cv2018".into()),
            period: Some("092026".into()),
            bir_received_at: Some(1_800_000_000),
            received_at: 1_800_000_030,
            stored_at: 1_800_000_060,
            size_bytes: 100,
            ticket: None,
            sent_through_share: false,
            match_state: "matched".into(),
            matched_return_key: None,
            receipt_id: None,
            raw_fetched_at: None,
            access: bir_core::bir_submit::MailAccess::Own,
            test: false,
            is_new: false,
            amended: None,
        }
    }

    #[test]
    fn the_confirmation_document_is_responsive_and_escapes_plain_text() {
        let parts = bir_core::confirmations::AccountConfirmationEmailParts {
            subject: Some("Tax Return Receipt Confirmation".into()),
            from: Some("BIR <ebirforms-noreply@bir.gov.ph>".into()),
            from_address: Some("ebirforms-noreply@bir.gov.ph".into()),
            to: Some("filer@example.test".into()),
            date: None,
            body_text: "File name: <x.xml>\nDate received by BIR: today".into(),
            body_html: None,
        };
        let html = confirmation_document(&row(), &parts);
        assert!(html.contains("width=device-width"), "{html}");
        assert!(html.contains("@media (max-width: 480px)"), "{html}");
        assert!(html.contains(r#"<div class="sheet sheet-flow""#), "{html}");
        assert_eq!(html.matches(r#"<div class="sheet"#).count(), 1, "{html}");
        assert!(
            html.contains(r#"<div class="page page-receipt confirmation-mail">"#),
            "{html}"
        );
        assert!(html.contains(r#"id="preview-paper""#), "{html}");
        assert!(html.contains("File name: &lt;x.xml&gt;"), "{html}");
        assert!(!html.contains("File name: <x.xml>"), "{html}");
        assert!(
            !html.contains("12345678900000-1601Cv2018-092026#123456789@buwiz.com#.xml<script"),
            "{html}"
        );
    }

    #[test]
    fn the_bir_filing_time_is_philippine_time_and_labelled_as_such() {
        let parts = bir_core::confirmations::AccountConfirmationEmailParts {
            subject: None,
            from: None,
            from_address: None,
            to: None,
            date: None,
            body_text: String::new(),
            body_html: None,
        };
        let html = confirmation_document(&row(), &parts);
        assert!(
            html.contains("15 January 2027, 04:00 PM PHT (UTC+8)"),
            "{html}"
        );
    }
    #[test]
    fn opening_a_confirmation_returns_no_path_and_leaves_no_source_file() {
        if crate::test_isolation::isolate() {
            return;
        }
        let names = || {
            let mut names: Vec<String> = bir_core::platform::print_previews_dir()
                .read_dir()
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .filter(|name| name.starts_with("bir-confirmation-"))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        };
        let before = names();
        let raw = concat!(
            "From: BIR <ebirforms-noreply@bir.gov.ph>\r\n",
            "To: filer@example.test\r\n",
            "Subject: Tax Return Receipt Confirmation\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "File name: x.xml\r\n",
        )
        .as_bytes();
        let opened = write_confirmation_preview(&row(), raw).expect("preview");
        assert!(matches!(opened, HostValue::Null));
        assert_eq!(names(), before, "the preview source was left on disk");
        let preview =
            crate::hooks::default_print_preview_state("account-confirmation-confirmation-1")
                .expect("the opened confirmation");
        assert_eq!(
            preview.receipt().map(|page| page.from.as_str()),
            Some("ebirforms-noreply@bir.gov.ph"),
            "the page writes the bare address, never the display name around it"
        );
        let page = preview.receipt().unwrap();
        assert_eq!(page.subject, "Tax Return Receipt Confirmation");
        assert_eq!(
            page.body_html, None,
            "the paper has the letter's plain text"
        );

        let first = preview.revision();
        write_confirmation_preview(&row(), raw).expect("preview");
        let again =
            crate::hooks::default_print_preview_state("account-confirmation-confirmation-1")
                .expect("the letter opened again");
        assert!(
            again.revision() > first,
            "a letter opened again is a newer request, so its open window comes to the front"
        );

        let test_letter = AccountConfirmation {
            test: true,
            ..row()
        };
        write_confirmation_preview(&test_letter, raw).expect("preview");
        let preview =
            crate::hooks::default_print_preview_state("account-confirmation-confirmation-1");
        let preview = preview.expect("the opened test letter");
        let page = preview.receipt().unwrap();
        assert_eq!(page.subject, "Test letter, not from the BIR");
        assert_eq!(page.from, "", "a test letter names no sender");
    }

    #[test]
    fn a_rate_limited_raw_download_names_the_retry_time() {
        let error = bir_core::bir_submit::ClientError::NotATry {
            status: 429,
            code: "rate_limited".into(),
            message: "limited".into(),
            wait_until: chrono::DateTime::from_timestamp(1_800_000_000, 0),
        };
        assert!(
            raw_download_error(&error)
                .message()
                .contains("Try again after 2027-01-15 08:00 UTC"),
            "{}",
            raw_download_error(&error).message()
        );
    }
}
