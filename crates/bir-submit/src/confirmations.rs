//! The account server's BIR-confirmations feed (relay protocol section 12).
//!
//! The client only carries the protocol: pages, one item and the raw mail.
//! When a sync runs, what it keeps and how items confirm returns belong to the
//! host crate.

use serde_json::Value;

use crate::client::{ClientError, Submitter};
use crate::mail::MailAccess;

/// The largest raw confirmation the protocol serves.
pub const RAW_CONFIRMATION_LIMIT: usize = 131_072;

const FEED_PATH: &str = "/api/bir-confirmations";

/// One confirmation item in the account-wide feed.
#[derive(Clone, PartialEq, Eq)]
pub struct BirConfirmation {
    pub id: String,
    pub profile_id: String,
    pub tin: String,
    pub file_name: Option<String>,
    pub form_type: Option<String>,
    pub period: Option<String>,
    /// The BIR's receipt minute, Unix seconds; null when the mail does not give it.
    pub bir_received_at: Option<i64>,
    /// When the mail server accepted the mail, Unix seconds.
    pub received_at: i64,
    /// When Buwiz stored the confirmation, Unix seconds; the feed's order.
    pub stored_at: i64,
    pub size_bytes: u64,
    /// The confirmed send's ticket id when it was issued to this account.
    pub ticket: Option<String>,
    /// The ticket belongs to a send another account made through a file grant.
    pub sent_through_share: bool,
    /// Whose letter it is for this account; the own one's on a server from before Mail.
    pub access: MailAccess,
    /// A test letter, not from the BIR.
    pub test: bool,
    /// Nobody of this account has read it.
    pub is_new: bool,
}

impl std::fmt::Debug for BirConfirmation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BirConfirmation")
            .field("id", &self.id)
            .field("profile_id", &"•••")
            .field("tin", &"•••")
            .field("file_name", &self.file_name.as_ref().map(|_| "•••"))
            .field("form_type", &self.form_type)
            .field("period", &self.period)
            .field("bir_received_at", &self.bir_received_at)
            .field("received_at", &self.received_at)
            .field("stored_at", &self.stored_at)
            .field("size_bytes", &self.size_bytes)
            .field("ticket", &self.ticket.as_ref().map(|_| "•••"))
            .field("sent_through_share", &self.sent_through_share)
            .field("access", &self.access)
            .field("test", &self.test)
            .field("is_new", &self.is_new)
            .finish()
    }
}

/// One page of [`BirConfirmation`]s. `next_cursor` is opaque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BirConfirmationPage {
    pub confirmations: Vec<BirConfirmation>,
    pub next_cursor: Option<String>,
    /// Items of this page whose shape could not be read. Their content is never logged.
    pub skipped: usize,
}

impl Submitter {
    /// Read one feed page: every letter this account may read, or only those
    /// of the row `profile_id`. `cursor` must be the server's `next_cursor`
    /// exactly as it came; the app never interprets it.
    ///
    /// `mail=1` asks for lent and test letters too. A server from before Mail
    /// does not know it and gives the account's own letters, as ever.
    pub async fn bir_confirmations(
        &self,
        cursor: Option<&str>,
        profile_id: Option<&str>,
    ) -> Result<BirConfirmationPage, ClientError> {
        let mut path = format!("{FEED_PATH}?mail=1");
        for (name, value) in [("profile_id", profile_id), ("cursor", cursor)] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                path.push_str(&format!("&{name}={}", encode(value)));
            }
        }
        let body = self.bearer_get(&path).await?;
        parse_page(&body)
    }

    /// Read one confirmation by id.
    pub async fn bir_confirmation(&self, id: &str) -> Result<BirConfirmation, ClientError> {
        let body = self.bearer_get(&confirmation_path(id)?).await?;
        parse_item(
            body.get("confirmation")
                .ok_or_else(|| unreadable("the answer has no confirmation"))?,
        )
    }

    /// Read the exact raw mail bytes of one confirmation.
    pub async fn bir_confirmation_raw(&self, id: &str) -> Result<Vec<u8>, ClientError> {
        let path = format!("{}/raw", confirmation_path(id)?);
        let (content_type, bytes) = self.bearer_get_bytes(&path).await?;
        let is_mail = content_type
            .as_deref()
            .and_then(|value| value.split(';').next())
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("message/rfc822"));
        if !is_mail {
            return Err(unreadable("the raw confirmation is not message/rfc822"));
        }
        if bytes.len() > RAW_CONFIRMATION_LIMIT {
            return Err(unreadable("the raw confirmation is over the protocol cap"));
        }
        Ok(bytes)
    }
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn confirmation_path(id: &str) -> Result<String, ClientError> {
    if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
        return Err(unreadable("malformed confirmation id"));
    }
    Ok(format!("{FEED_PATH}/{}", encode(id)))
}

fn unreadable(reason: &str) -> ClientError {
    ClientError::Other(format!("unreadable confirmations answer: {reason}"))
}

fn parse_page(body: &Value) -> Result<BirConfirmationPage, ClientError> {
    let rows = body
        .get("confirmations")
        .and_then(Value::as_array)
        .ok_or_else(|| unreadable("the answer has no confirmations list"))?;
    let mut confirmations = Vec::with_capacity(rows.len());
    let mut skipped = 0usize;
    for row in rows {
        match parse_item(row) {
            Ok(item) => confirmations.push(item),
            Err(_) => {
                skipped += 1;
                tracing::warn!("skipping one unreadable confirmation feed item");
            }
        }
    }
    let next_cursor = match body.get("next_cursor") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|cursor| !cursor.is_empty())
                .ok_or_else(|| unreadable("next_cursor is not a string"))?
                .to_owned(),
        ),
    };
    Ok(BirConfirmationPage {
        confirmations,
        next_cursor,
        skipped,
    })
}

fn parse_item(row: &Value) -> Result<BirConfirmation, ClientError> {
    let text = |key: &str| {
        row.get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| unreadable(&format!("{key} is not a string")))
    };
    let optional_text = |key: &str| match row.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .map(str::to_owned)
            .map(Some)
            .ok_or_else(|| unreadable(&format!("{key} is not a string or null"))),
    };
    let integer = |key: &str| {
        row.get(key)
            .and_then(Value::as_i64)
            .ok_or_else(|| unreadable(&format!("{key} is not an integer")))
    };
    let optional_integer = |key: &str| match row.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| unreadable(&format!("{key} is not an integer or null"))),
    };
    // Of Mail: a server from before it sends none of these.
    let flag = |key: &str| row.get(key).and_then(Value::as_bool).unwrap_or(false);
    Ok(BirConfirmation {
        id: text("id")?,
        profile_id: text("profile_id")?,
        tin: text("tin")?,
        file_name: optional_text("file_name")?,
        form_type: optional_text("form_type")?,
        period: optional_text("period")?,
        bir_received_at: optional_integer("bir_received_at")?,
        received_at: integer("received_at")?,
        stored_at: integer("stored_at")?,
        size_bytes: row
            .get("size_bytes")
            .and_then(Value::as_u64)
            .ok_or_else(|| unreadable("size_bytes is not an integer"))?,
        ticket: optional_text("ticket")?,
        sent_through_share: row
            .get("sent_through_share")
            .and_then(Value::as_bool)
            .ok_or_else(|| unreadable("sent_through_share is not a boolean"))?,
        access: match row.get("access").and_then(Value::as_str) {
            Some("lent") => MailAccess::Lent,
            _ => MailAccess::Own,
        },
        test: flag("test"),
        is_new: flag("new"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    fn item(id: &str, stored_at: i64) -> Value {
        json!({
            "id": id,
            "profile_id": "profile-1",
            "tin": "123-456-789-00000",
            "file_name": null,
            "form_type": null,
            "period": null,
            "bir_received_at": null,
            "received_at": stored_at - 20,
            "stored_at": stored_at,
            "size_bytes": 4200,
            "ticket": null,
            "sent_through_share": false
        })
    }

    #[test]
    fn a_feed_page_reads_null_fields_and_an_opaque_cursor() {
        let mut shared = item("c2", 99);
        shared["ticket"] = json!("jti-1");
        let page = parse_page(&json!({
            "confirmations": [item("c1", 100), shared],
            "next_cursor": "MTAwOmMx=="
        }))
        .unwrap();
        assert_eq!(page.confirmations.len(), 2);
        assert_eq!(page.confirmations[0].ticket, None);
        assert_eq!(page.confirmations[1].ticket.as_deref(), Some("jti-1"));
        assert_eq!(page.next_cursor.as_deref(), Some("MTAwOmMx=="));
    }

    #[test]
    fn a_confirmation_debug_masks_taxpayer_mail_and_ticket() {
        let mut row = item("c1", 100);
        row["file_name"] = json!("12345678900000-1701-012024#123456789@buwiz.com#.xml");
        row["ticket"] = json!("jti-secret");
        let one = parse_item(&row).unwrap();
        let shown = format!("{one:?}");
        for secret in [
            "profile-1",
            "123-456-789-00000",
            "12345678900000-1701-012024#123456789@buwiz.com#.xml",
            "123456789@buwiz.com",
            "jti-secret",
        ] {
            assert!(!shown.contains(secret), "debug printed {secret}");
        }
        assert!(shown.contains("•••"));
    }

    #[test]
    fn one_malformed_feed_item_is_skipped_and_the_cursor_still_reads() {
        let page = parse_page(&json!({
            "confirmations": [item("c1", 100), {"id": "broken"}],
            "next_cursor": "after-broken"
        }))
        .unwrap();
        assert_eq!(page.confirmations.len(), 1);
        assert_eq!(page.confirmations[0].id, "c1");
        assert_eq!(page.skipped, 1);
        assert_eq!(page.next_cursor.as_deref(), Some("after-broken"));
    }

    #[tokio::test]
    async fn the_feed_client_sends_the_cursor_exactly_as_opaque_text() {
        let answer = json!({"confirmations": [item("c1", 100)], "next_cursor": null});
        let (url, seen) = serve(move |_| Answer::json(200, &answer));
        let client = submitter(&url, true, Vec::new());
        let page = client
            .bir_confirmations(Some("cursor/with+padding="), None)
            .await
            .unwrap();
        assert_eq!(page.confirmations[0].id, "c1");
        let request = seen.lock().unwrap()[0].clone();
        assert_eq!(request.method, "GET");
        assert_eq!(
            request.path,
            "/api/bir-confirmations?mail=1&cursor=cursor%2Fwith%2Bpadding%3D"
        );
        assert_eq!(request.header("authorization"), Some("Bearer a"));
    }

    #[tokio::test]
    async fn the_letters_of_one_row_are_asked_for_by_its_id() {
        let answer = json!({"confirmations": [], "next_cursor": null});
        let (url, seen) = serve(move |_| Answer::json(200, &answer));
        let client = submitter(&url, true, Vec::new());
        client.bir_confirmations(None, Some("p-1")).await.unwrap();
        client
            .bir_confirmations(Some("next"), Some("p-1"))
            .await
            .unwrap();
        let paths: Vec<String> = (seen.lock().unwrap().iter())
            .map(|request| request.path.clone())
            .collect();
        assert_eq!(
            paths,
            [
                "/api/bir-confirmations?mail=1&profile_id=p-1",
                "/api/bir-confirmations?mail=1&profile_id=p-1&cursor=next",
            ]
        );
    }

    #[test]
    fn a_letter_says_whose_it_is_and_an_older_server_means_the_own() {
        let older = parse_item(&item("c1", 100)).unwrap();
        assert_eq!(older.access, MailAccess::Own);
        assert!(!older.test && !older.is_new);
        let mut row = item("c2", 100);
        row["access"] = json!("lent");
        row["test"] = json!(true);
        row["new"] = json!(true);
        let letter = parse_item(&row).unwrap();
        assert_eq!(letter.access, MailAccess::Lent);
        assert!(letter.test && letter.is_new);
    }

    #[tokio::test]
    async fn the_single_item_and_raw_mail_read_their_protocol_shapes() {
        let (url, seen) = serve(|request| {
            if request.path.ends_with("/raw") {
                Answer {
                    status: 200,
                    headers: vec![("content-type", "message/rfc822".into())],
                    body: "From: ebirforms-noreply@bir.gov.ph\r\n\r\nFile name: f.xml\r\n".into(),
                }
            } else {
                Answer::json(200, &json!({"confirmation": item("c1", 100)}))
            }
        });
        let client = submitter(&url, true, Vec::new());
        let one = client.bir_confirmation("c1").await.unwrap();
        assert_eq!(one.stored_at, 100);
        let raw = client.bir_confirmation_raw("c1").await.unwrap();
        assert!(raw.starts_with(b"From: ebirforms-noreply@bir.gov.ph"));
        let paths = seen
            .lock()
            .unwrap()
            .iter()
            .map(|request| request.path.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            paths,
            vec![
                "/api/bir-confirmations/c1".to_string(),
                "/api/bir-confirmations/c1/raw".to_string()
            ]
        );
    }

    #[tokio::test]
    async fn raw_mail_must_be_mail_within_the_protocol_cap() {
        let big = "x".repeat(RAW_CONFIRMATION_LIMIT + 1);
        let (url, _) = serve(move |_| Answer {
            status: 200,
            headers: vec![("content-type", "message/rfc822".into())],
            body: big.clone(),
        });
        let client = submitter(&url, true, Vec::new());
        assert!(matches!(
            client.bir_confirmation_raw("c1").await,
            Err(ClientError::Other(_))
        ));
    }

    #[tokio::test]
    async fn raw_mail_without_content_length_is_capped_mid_stream() {
        let big = "x".repeat(RAW_CONFIRMATION_LIMIT + 1);
        let (url, _) = serve(move |_| {
            Answer {
                status: 200,
                headers: vec![("content-type", "message/rfc822".into())],
                body: big.clone(),
            }
            .without_content_length()
        });
        let client = submitter(&url, true, Vec::new());
        let Err(ClientError::Other(error)) = client.bir_confirmation_raw("c1").await else {
            panic!("the uncapped streaming read did not fail");
        };
        assert_eq!(error, "the response is over the raw confirmation byte cap");
    }

    #[tokio::test]
    async fn a_server_error_body_is_capped_before_json_parsing() {
        let huge = "x".repeat(64 * 1024);
        let answer = json!({"error":{"code":"huge_error","message":huge}});
        let (url, _) = serve(move |_| Answer::json(500, &answer));
        let client = submitter(&url, true, Vec::new());
        let Err(ClientError::Server { status, code, .. }) =
            client.bir_confirmations(None, None).await
        else {
            panic!("the server refusal did not fail the read");
        };
        assert_eq!(status, 500);
        assert_eq!(
            code, "error",
            "the oversized body is cut before it can parse"
        );
    }

    #[tokio::test]
    async fn a_rate_limit_keeps_its_retry_after_time() {
        let answer = json!({"error":{"code":"rate_limited","message":"too many reads"}});
        let (url, _) = serve(move |_| Answer::json(429, &answer).with("retry-after", "7"));
        let client = submitter(&url, true, Vec::new());
        let Err(ClientError::NotATry {
            status,
            code,
            wait_until,
            ..
        }) = client.bir_confirmations(None, None).await
        else {
            panic!("the read did not answer rate_limited");
        };
        assert_eq!((status, code.as_str()), (429, "rate_limited"));
        assert!(wait_until.is_some());
    }
}
