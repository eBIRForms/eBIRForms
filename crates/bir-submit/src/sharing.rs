//! Sharing invites addressed to the signed-in account (`GET /api/invites`),
//! Ask-to-file requests, and the owner's answers to those requests.
//! A practice account's invite 403 is an empty list, because store reviewers
//! must never see an error for a screen that simply has nothing shared to it.

use serde_json::Value;

use crate::client::{ClientError, Submitter};
use crate::verification::{PaperError, paper_error};

pub(crate) const INVITES_PATH: &str = "/api/invites";
pub(crate) const ACCESS_REQUESTS_PATH: &str = "/api/access-requests";
pub(crate) const PROFILE_PATH: &str = "/api/tax-profiles";

/// One Ask-to-file request as the asker's write or the owner's answer
/// returns it. Times are Unix seconds; `answered_at` is null while open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareRequest {
    pub id: String,
    pub tax_profile_id: String,
    pub state: String,
    pub asked_at: i64,
    pub answered_at: Option<i64>,
}

impl ShareRequest {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            id: row["id"].as_str()?.to_owned(),
            tax_profile_id: row["tax_profile_id"].as_str()?.to_owned(),
            state: row["state"].as_str()?.to_owned(),
            asked_at: row["asked_at"].as_i64()?,
            answered_at: row["answered_at"].as_i64(),
        })
    }
}

/// One open Ask-to-file request on the owner's list.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountAccessRequest {
    pub id: String,
    pub requester_email: String,
    pub tax_profile_id: String,
    pub tin_masked: String,
    pub state: String,
    pub asked_at: i64,
}

impl AccountAccessRequest {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            id: row["id"].as_str()?.to_owned(),
            requester_email: row["requester_email"].as_str()?.to_owned(),
            tax_profile_id: row["tax_profile_id"].as_str()?.to_owned(),
            tin_masked: row["tin_masked"].as_str()?.to_owned(),
            state: row["state"].as_str()?.to_owned(),
            asked_at: row["asked_at"].as_i64()?,
        })
    }
}

impl std::fmt::Debug for AccountAccessRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountAccessRequest")
            .field("id", &self.id)
            .field("requester_email", &"•••")
            .field("tax_profile_id", &self.tax_profile_id)
            .field("tin_masked", &"•••")
            .field("state", &self.state)
            .field("asked_at", &self.asked_at)
            .finish()
    }
}

/// The owner's answer to an Ask-to-file request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareAnswer {
    Decline,
    View,
    File,
}

impl ShareAnswer {
    fn wire(self) -> &'static str {
        match self {
            ShareAnswer::Decline => "decline",
            ShareAnswer::View => "view",
            ShareAnswer::File => "file",
        }
    }
}

fn ask_wait(seconds: &i64) -> String {
    let seconds = (*seconds).max(1);
    if seconds >= 86_400 {
        return "tomorrow".to_owned();
    }
    if seconds >= 3_600 {
        let hours = (seconds + 3_599) / 3_600;
        return if hours == 1 {
            "in 1 hour".to_owned()
        } else {
            format!("in {hours} hours")
        };
    }
    let minutes = (seconds + 59) / 60;
    if minutes == 1 {
        "in 1 minute".to_owned()
    } else {
        format!("in {minutes} minutes")
    }
}

/// Why a sharing call failed, in the app's words. Server messages are never
/// passed through here: the screen either has a sentence for the code or
/// shows the generic code line.
#[derive(Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShareError {
    /// 429 on Ask to file. The wait comes from `Retry-After`, not from the
    /// server's message, and never names whether the limit is the caller's
    /// or the owner's row's.
    #[error("You can't ask right now. Try again {}.", ask_wait(.retry_after))]
    AskRateLimited { retry_after: i64 },
    /// 409 `too_many_requests` on Ask to file: twenty asks are still open.
    #[error("You have 20 requests waiting. Wait for an answer first.")]
    TooManyRequests,
    /// 409 `request_too_soon` on Ask to file.
    #[error("You can ask again 7 days after a decline.")]
    AskTooSoon,
    /// The server says the displayed state is stale; the caller reads the
    /// list again and shows no error line.
    #[error("The sharing state changed.")]
    StateChanged,
    /// 404 or an already-answered/expired request on the owner's answer.
    #[error("This request is no longer open.")]
    RequestGone,
    /// 409 `share_exists` on the owner's answer.
    #[error("This TIN is already shared with that account.")]
    ShareExists,
    /// 409 `too_many_shares` on the owner's answer.
    #[error("This TIN is shared with 20 accounts. Remove one first.")]
    TooManyShares,
    #[error("Buwiz can't be reached.")]
    Offline,
    #[error("Sign in to Buwiz again.")]
    SignedOut,
    /// Any other answer; `message` is the server's and is not shown.
    #[error("Buwiz could not do this.")]
    Other { code: String, message: String },
}

impl std::fmt::Debug for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShareError::AskRateLimited { retry_after } => {
                write!(f, "AskRateLimited({retry_after})")
            }
            ShareError::Other { code, .. } => write!(f, "Other({code})"),
            other => f.write_str(other.code()),
        }
    }
}

impl ShareError {
    /// The stable server or client code.
    pub fn code(&self) -> &str {
        match self {
            ShareError::AskRateLimited { .. } => "rate_limited",
            ShareError::TooManyRequests => "too_many_requests",
            ShareError::AskTooSoon => "request_too_soon",
            ShareError::StateChanged => "state_changed",
            ShareError::RequestGone => "request_gone",
            ShareError::ShareExists => "share_exists",
            ShareError::TooManyShares => "too_many_shares",
            ShareError::Offline => "offline",
            ShareError::SignedOut => "signed_out",
            ShareError::Other { code, .. } => code,
        }
    }

    /// The list should be read again rather than showing this as an error.
    pub fn refreshes_list(&self) -> bool {
        matches!(self, ShareError::StateChanged)
    }
}

fn retry_seconds(wait_until: Option<chrono::DateTime<chrono::Utc>>) -> i64 {
    wait_until
        .map(|until| {
            (until - chrono::Utc::now())
                .num_seconds()
                .saturating_add(1)
                .max(1)
        })
        .unwrap_or(60)
}

fn share_error(error: ClientError, ask: bool) -> ShareError {
    match error {
        ClientError::SignedOut | ClientError::DeviceRevoked => ShareError::SignedOut,
        ClientError::Server {
            status: 401, code, ..
        } if code == "invalid_token" => ShareError::SignedOut,
        ClientError::Network(_) => ShareError::Offline,
        ClientError::NotATry {
            status: 429,
            wait_until,
            ..
        } if ask => ShareError::AskRateLimited {
            retry_after: retry_seconds(wait_until),
        },
        ClientError::Server {
            status,
            code,
            message,
            ..
        }
        | ClientError::NotATry {
            status,
            code,
            message,
            ..
        } => match code.as_str() {
            "too_many_requests" if ask && status == 409 => ShareError::TooManyRequests,
            "request_too_soon" if ask => ShareError::AskTooSoon,
            "tin_not_owned_elsewhere" | "request_already_open" if ask => ShareError::StateChanged,
            "share_exists" if ask => ShareError::StateChanged,
            "not_found" | "request_expired" | "request_already_answered" if !ask => {
                ShareError::RequestGone
            }
            "share_exists" if !ask => ShareError::ShareExists,
            "too_many_shares" if !ask => ShareError::TooManyShares,
            _ => ShareError::Other { code, message },
        },
        error @ (ClientError::DeviceKeyMissing | ClientError::InstallInUse) => ShareError::Other {
            code: "device_not_registered".into(),
            message: error.to_string(),
        },
        ClientError::Account(message) | ClientError::Other(message) => ShareError::Other {
            code: "unreadable".into(),
            message,
        },
    }
}

fn unreadable_share() -> ShareError {
    ShareError::Other {
        code: "unreadable".into(),
        message: "Buwiz answered in a way Buwiz Forms could not read.".into(),
    }
}

/// One open invite addressed to the caller's proven sign-in address.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountInvite {
    pub id: String,
    pub tin_masked: String,
    pub registered_name: String,
    pub role: String,
    pub inviter_email: String,
    pub created_at: i64,
    pub expires_at: i64,
}

impl std::fmt::Debug for AccountInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountInvite")
            .field("id", &self.id)
            .field("tin_masked", &"•••")
            .field("registered_name", &"•••")
            .field("role", &self.role)
            .field("inviter_email", &"•••")
            .field("created_at", &self.created_at)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// The readable invites and the count of rows the server sent but this app
/// could not read. The count reaches the screen; unreadable rows never hide
/// the readable ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountInvites {
    pub invites: Vec<AccountInvite>,
    pub unreadable_count: usize,
}

fn unreadable_invite_log(index: usize) -> String {
    format!("account invite row {index} unreadable: id missing or bad; leaving it out")
}

impl AccountInvite {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            id: row["id"].as_str()?.to_owned(),
            tin_masked: row["tin_masked"].as_str().unwrap_or_default().to_owned(),
            registered_name: row["registered_name"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            role: row["role"].as_str().unwrap_or_default().to_owned(),
            inviter_email: row["inviter_email"].as_str().unwrap_or_default().to_owned(),
            created_at: row["created_at"].as_i64().unwrap_or(0),
            expires_at: row["expires_at"].as_i64().unwrap_or(0),
        })
    }
}

fn unreadable() -> PaperError {
    PaperError::Other {
        code: "unreadable".into(),
        message: "Buwiz answered in a way Buwiz Forms could not read.".into(),
    }
}

impl Submitter {
    /// The open sharing invites addressed to this account. `403
    /// account_practice` is success with no invites: practice accounts exist
    /// for store review and never share or receive shares.
    pub async fn account_invites(&self) -> Result<AccountInvites, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let body = match self.bearer_get(INVITES_PATH).await.map_err(paper_error) {
            Err(PaperError::Server {
                status: 403, code, ..
            }) if code == "account_practice" => return Ok(AccountInvites::default()),
            other => other?,
        };
        let items = body["invites"].as_array().ok_or_else(unreadable)?;
        let mut unreadable_count = 0;
        let invites = items
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let invite = AccountInvite::parse(row);
                if invite.is_none() {
                    unreadable_count += 1;
                    tracing::warn!("{}", unreadable_invite_log(index));
                }
                invite
            })
            .collect();
        Ok(AccountInvites {
            invites,
            unreadable_count,
        })
    }

    /// Ask the owner of the account row `id` for filing access. The kept
    /// TIN list is dropped after a write that may have changed it, so the
    /// next read shows the true state.
    pub async fn ask_to_file(&self, id: &str) -> Result<ShareRequest, ShareError> {
        if self.login().is_none() {
            return Err(ShareError::SignedOut);
        }
        let asked = self
            .bearer_send(
                reqwest::Method::POST,
                &format!("{PROFILE_PATH}/{id}/access-request"),
                None,
            )
            .await
            .map_err(|error| share_error(error, true));
        if asked.as_ref().map_or_else(
            |error| error.refreshes_list() || *error == ShareError::Offline,
            |_| true,
        ) {
            self.tins.invalidate();
        }
        ShareRequest::parse(&asked?["request"]).ok_or_else(unreadable_share)
    }

    /// The open Ask-to-file requests on the caller's own TINs, oldest first.
    pub async fn access_requests(&self) -> Result<Vec<AccountAccessRequest>, ShareError> {
        if self.login().is_none() {
            return Err(ShareError::SignedOut);
        }
        let body = self
            .bearer_get(ACCESS_REQUESTS_PATH)
            .await
            .map_err(|error| share_error(error, false))?;
        body["requests"]
            .as_array()
            .ok_or_else(unreadable_share)?
            .iter()
            .map(AccountAccessRequest::parse)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(unreadable_share)
    }

    /// Answer one open Ask-to-file request. `answer` is the server's exact
    /// verb: decline, view or file.
    pub async fn answer_access_request(
        &self,
        id: &str,
        answer: ShareAnswer,
    ) -> Result<ShareRequest, ShareError> {
        if self.login().is_none() {
            return Err(ShareError::SignedOut);
        }
        let body = serde_json::json!({"answer": answer.wire()});
        let answered = self
            .bearer_send(
                reqwest::Method::POST,
                &format!("{ACCESS_REQUESTS_PATH}/{id}/answer"),
                Some(&body),
            )
            .await
            .map_err(|error| share_error(error, false))?;
        ShareRequest::parse(&answered["request"]).ok_or_else(unreadable_share)
    }

    /// Test-only loopback hook: put one TIN into a sharing state, or create
    /// one open ask for it. This route exists only in the mock account
    /// server; production answers as any unknown route does.
    pub async fn test_sharing(&self, tin: &str, act: &str, value: &str) -> Result<(), ShareError> {
        if self.login().is_none() {
            return Err(ShareError::SignedOut);
        }
        let body = serde_json::json!({"tin": tin, "act": act, "value": value});
        self.bearer_send(reqwest::Method::POST, "/api/test/sharing", Some(&body))
            .await
            .map_err(|error| share_error(error, false))?;
        self.tins.invalidate();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::sharing::{
        AccountAccessRequest, AccountInvite, AccountInvites, ShareAnswer, ShareError,
        unreadable_invite_log,
    };
    use crate::testkit::{Answer, serve, submitter};

    #[test]
    fn the_unreadable_invite_log_names_only_the_index_and_bad_field() {
        let line = unreadable_invite_log(3);
        assert!(line.contains("row 3"));
        assert!(line.contains("id missing or bad"));
        assert!(!line.contains("owner@example.com"));
        assert!(!line.contains("SANTOS"));
    }

    #[test]
    fn an_invite_debug_masks_the_taxpayer_and_inviter() {
        let invite = AccountInvite {
            id: "invite-1".into(),
            tin_masked: "***-***-789-00000".into(),
            registered_name: "SANTOS, ANA MARIE".into(),
            role: "file".into(),
            inviter_email: "owner@example.com".into(),
            created_at: 100,
            expires_at: 200,
        };
        let debug = format!("{invite:?}");
        assert!(debug.contains("invite-1"));
        assert!(debug.contains("file"));
        assert!(!debug.contains("789"));
        assert!(!debug.contains("SANTOS"));
        assert!(!debug.contains("owner@example.com"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ask_to_file_writes_no_body_and_reads_the_request() {
        let (url, seen) = serve(|seen| {
            assert_eq!(seen.method, "POST");
            assert_eq!(seen.path, "/api/tax-profiles/profile-1/access-request");
            assert!(seen.body.is_empty());
            Answer::json(
                201,
                &json!({"request":{"id":"ask-1","tax_profile_id":"profile-1","state":"open","asked_at":100,"answered_at":null}}),
            )
        });
        let app = submitter(&url, true, Vec::new());
        let request = app.ask_to_file("profile-1").await.unwrap();
        assert_eq!(request.id, "ask-1");
        assert_eq!(request.tax_profile_id, "profile-1");
        assert_eq!(request.state, "open");
        assert_eq!(request.asked_at, 100);
        assert_eq!(request.answered_at, None);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn access_requests_read_and_answers_write_their_routes() {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counting = calls.clone();
        let (url, seen) = serve(move |seen| {
            let call = counting.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            match call {
                0 => {
                    assert_eq!(seen.method, "GET");
                    assert_eq!(seen.path, "/api/access-requests");
                    Answer::json(
                        200,
                        &json!({"requests":[{"id":"ask-1","requester_email":"asker@example.test","tax_profile_id":"profile-1","tin_masked":"***-***-789-00000","state":"open","asked_at":100}]}),
                    )
                }
                _ => {
                    assert_eq!(seen.method, "POST");
                    assert_eq!(seen.path, "/api/access-requests/ask-1/answer");
                    assert_eq!(seen.body, r#"{"answer":"file"}"#);
                    Answer::json(
                        200,
                        &json!({"request":{"id":"ask-1","tax_profile_id":"profile-1","state":"file","asked_at":100,"answered_at":200,"requester_email":"asker@example.test"}}),
                    )
                }
            }
        });
        let app = submitter(&url, true, Vec::new());
        let requests = app.access_requests().await.unwrap();
        assert_eq!(
            requests,
            vec![AccountAccessRequest {
                id: "ask-1".into(),
                requester_email: "asker@example.test".into(),
                tax_profile_id: "profile-1".into(),
                tin_masked: "***-***-789-00000".into(),
                state: "open".into(),
                asked_at: 100,
            }]
        );
        let answered = app
            .answer_access_request("ask-1", ShareAnswer::File)
            .await
            .unwrap();
        assert_eq!(answered.state, "file");
        assert_eq!(answered.answered_at, Some(200));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ask_refusals_use_the_apps_words_and_keep_the_wait() {
        for (retry_after, expected) in [
            (720, "You can't ask right now. Try again in 12 minutes."),
            (10_800, "You can't ask right now. Try again in 3 hours."),
            (86_400, "You can't ask right now. Try again tomorrow."),
        ] {
            let body = json!({"error":{"code":"rate_limited","message":"server words that must not be shown"}});
            let (url, _) = serve(move |_| {
                Answer::json(429, &body).with("retry-after", retry_after.to_string())
            });
            let app = submitter(&url, true, Vec::new());
            let error = app.ask_to_file("profile-1").await.unwrap_err();
            assert_eq!(error.to_string(), expected);
            assert!(!error.to_string().contains("server words"));
        }

        for (code, expected) in [
            (
                "too_many_requests",
                "You have 20 requests waiting. Wait for an answer first.",
            ),
            (
                "request_too_soon",
                "You can ask again 7 days after a decline.",
            ),
        ] {
            let body = json!({"error":{"code":code,"message":"server words"}});
            let (url, _) = serve(move |_| Answer::json(409, &body));
            let app = submitter(&url, true, Vec::new());
            let error = app.ask_to_file("profile-1").await.unwrap_err();
            assert_eq!(error.to_string(), expected);
        }

        for code in [
            "tin_not_owned_elsewhere",
            "share_exists",
            "request_already_open",
        ] {
            let body = json!({"error":{"code":code,"message":"server words"}});
            let status = if code == "tin_not_owned_elsewhere" {
                404
            } else {
                409
            };
            let (url, _) = serve(move |_| Answer::json(status, &body));
            let app = submitter(&url, true, Vec::new());
            let error = app.ask_to_file("profile-1").await.unwrap_err();
            assert_eq!(error, ShareError::StateChanged, "{code}");
            assert!(error.refreshes_list());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn answer_refusals_use_the_apps_words() {
        for (status, code, answer, expected) in [
            (
                404,
                "not_found",
                ShareAnswer::Decline,
                "This request is no longer open.",
            ),
            (
                409,
                "request_expired",
                ShareAnswer::Decline,
                "This request is no longer open.",
            ),
            (
                409,
                "request_already_answered",
                ShareAnswer::View,
                "This request is no longer open.",
            ),
            (
                409,
                "share_exists",
                ShareAnswer::View,
                "This TIN is already shared with that account.",
            ),
            (
                409,
                "too_many_shares",
                ShareAnswer::File,
                "This TIN is shared with 20 accounts. Remove one first.",
            ),
        ] {
            let body = json!({"error":{"code":code,"message":"server words"}});
            let (url, _) = serve(move |_| Answer::json(status, &body));
            let app = submitter(&url, true, Vec::new());
            let error = app
                .answer_access_request("ask-1", answer)
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), expected, "{code}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn sharing_generic_errors_and_sign_in_use_the_apps_words() {
        let body = json!({"error":{"code":"strange_code","message":"server words"}});
        let (url, _) = serve(move |_| Answer::json(418, &body));
        let app = submitter(&url, true, Vec::new());
        let error = app.access_requests().await.unwrap_err();
        assert_eq!(error.to_string(), "Buwiz could not do this.");
        assert_eq!(error.code(), "strange_code");
        assert_eq!(format!("{error:?}"), "Other(strange_code)");
        let signed_out = submitter(&url, false, Vec::new());
        assert_eq!(
            signed_out.access_requests().await.unwrap_err().to_string(),
            "Sign in to Buwiz again."
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn invites_read_and_a_practice_refusal_is_an_empty_list() {
        let practice = json!({"error":{"code":"account_practice","message":"This is a practice account: Buwiz never shares its papers."}});
        let invite = json!({
            "id":"invite-1",
            "tin_masked":"***-***-789-00000",
            "registered_name":"SANTOS, ANA MARIE",
            "role":"file",
            "inviter_email":"owner@example.com",
            "created_at":100,
            "expires_at":200,
        });
        let answers = std::sync::Arc::new(std::sync::Mutex::new(vec![
            Answer::json(403, &practice),
            Answer::json(
                200,
                &json!({"invites":[{"registered_name":"missing its id"}, invite]}),
            ),
        ]));
        let (url, seen) = serve(move |seen| {
            assert_eq!(seen.method, "GET");
            assert_eq!(seen.path, "/api/invites");
            answers.lock().unwrap().remove(0)
        });
        let app = submitter(&url, true, Vec::new());
        assert_eq!(
            app.account_invites().await.unwrap(),
            AccountInvites::default()
        );
        let read = app.account_invites().await.unwrap();
        assert_eq!(read.unreadable_count, 1);
        assert_eq!(read.invites.len(), 1);
        assert_eq!(read.invites[0].id, "invite-1");
        assert_eq!(read.invites[0].role, "file");
        assert_eq!(read.invites[0].expires_at, 200);
        assert_eq!(seen.lock().unwrap().len(), 2);
    }
}
