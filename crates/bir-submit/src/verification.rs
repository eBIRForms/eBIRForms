//! Verification papers of a TIN on the signed-in Buwiz account: reading one
//! tax-profile row, adding or removing its papers, sending them for review,
//! and the desktop-to-phone hand-off (buwiz-com `docs/relay-protocol.md` §8).
//!
//! The server is the contract. This module adds no retry of its own past the
//! shared bearer-token refresh: every refusal reaches the host with the
//! server's sentence, and no paper's bytes are ever read back.

use serde_json::Value;

use crate::client::{ClientError, Submitter};
use crate::tins::{AccountTin, TinStatus};

/// The largest paper the server takes, in bytes.
pub const MAX_PAPER_BYTES: usize = 10 * 1024 * 1024;
pub(crate) const PROFILE_PATH: &str = "/api/tax-profiles";

/// Every verification paper kind the account API defines. Keeping this list
/// client-side also keeps a bad kind out of the document path.
pub const PAPER_KINDS: [&str; 6] = [
    "tin_id",
    "selfie",
    "national_id",
    "form_2303",
    "government_id",
    "authority",
];

/// Whether `kind` is one of the API's verification paper kinds.
pub fn verification_paper_kind(kind: &str) -> bool {
    PAPER_KINDS.contains(&kind)
}

fn invalid_paper_kind() -> PaperError {
    PaperError::Other {
        code: "wrong_documents".into(),
        message: "This paper does not belong to TIN verification.".into(),
    }
}

/// One paper a profile row holds, as the server lists it (never its bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxProfileDocument {
    pub kind: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub sha256: Option<String>,
}

impl TaxProfileDocument {
    fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            kind: row["kind"].as_str()?.to_owned(),
            filename: row["filename"].as_str().unwrap_or_default().to_owned(),
            content_type: row["content_type"].as_str().unwrap_or_default().to_owned(),
            size_bytes: row["size_bytes"].as_u64().unwrap_or(0),
            sha256: row["sha256"].as_str().map(str::to_owned),
        })
    }
}

/// One fixed reason of a `needs_fix` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxProfileFixReason {
    pub code: String,
    pub label: String,
    pub message: String,
}

/// The verification part of one profile row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaxProfileVerification {
    pub required: Vec<String>,
    pub required_if_company: Vec<String>,
    pub documents: Vec<TaxProfileDocument>,
    pub fix_reasons: Vec<TaxProfileFixReason>,
    pub fix_note: Option<String>,
}

impl TaxProfileVerification {
    fn parse(row: &Value) -> Self {
        let strings = |key: &str| {
            row[key]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            required: strings("required"),
            required_if_company: strings("required_if_company"),
            documents: row["documents"]
                .as_array()
                .map(|items| items.iter().filter_map(TaxProfileDocument::parse).collect())
                .unwrap_or_default(),
            fix_reasons: row["fix"]["reasons"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|reason| {
                            Some(TaxProfileFixReason {
                                code: reason["code"].as_str()?.to_owned(),
                                label: reason["label"].as_str().unwrap_or_default().to_owned(),
                                message: reason["message"].as_str().unwrap_or_default().to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            fix_note: row["fix"]["note"]
                .as_str()
                .map(str::trim)
                .filter(|note| !note.is_empty())
                .map(str::to_owned),
        }
    }

    /// Whether `kind` already has a paper on the row.
    pub fn has_document(&self, kind: &str) -> bool {
        self.documents.iter().any(|document| document.kind == kind)
    }
}

/// One tax-profile row as `GET /api/tax-profiles/{id}` answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountTaxProfile {
    pub row: AccountTin,
    pub verification: TaxProfileVerification,
}

impl AccountTaxProfile {
    /// Parses the object in a `{"profile": …}` answer (pass that object,
    /// not the carrier). `None` when the row itself cannot be read.
    pub fn parse(row: &Value) -> Option<Self> {
        Some(Self {
            row: AccountTin::parse(row)?,
            verification: TaxProfileVerification::parse(&row["verification"]),
        })
    }
}

/// A paper the app is about to write. `bytes` are memory-only and are never
/// logged; `Debug` shows only metadata.
#[derive(Clone, PartialEq, Eq)]
pub struct TaxProfilePaper {
    pub kind: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for TaxProfilePaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaxProfilePaper")
            .field("kind", &self.kind)
            .field("filename", &self.filename)
            .field("content_type", &self.content_type)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// A hand-off link, either just created (`url` present) or being polled
/// (`state` present).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaxProfileHandoff {
    pub url: Option<String>,
    pub state: Option<String>,
    pub expires_at: Option<i64>,
    /// The kinds the phone added through this link.
    pub received: Vec<String>,
}

impl TaxProfileHandoff {
    fn parse(row: &Value) -> Self {
        Self {
            url: row["url"].as_str().map(str::to_owned),
            state: row["state"].as_str().map(str::to_owned),
            expires_at: row["expires_at"].as_i64(),
            received: row["received"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

/// Why a verification call failed. A server refusal keeps the server's
/// sentence in `message`; `Display` is exactly that sentence so the screen
/// can show it unchanged.
#[derive(Clone, PartialEq, Eq, thiserror::Error)]
pub enum PaperError {
    #[error("Sign in to Buwiz to verify this TIN.")]
    SignedOut,
    #[error("Buwiz can't be reached.")]
    Offline,
    #[error("{message}")]
    Server {
        status: u16,
        code: String,
        message: String,
    },
    #[error("{message}")]
    Other { code: String, message: String },
}

impl std::fmt::Debug for PaperError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PaperError::SignedOut => f.write_str("SignedOut"),
            PaperError::Offline => f.write_str("Offline"),
            PaperError::Server { status, code, .. } => write!(f, "Server({status},{code})"),
            PaperError::Other { code, .. } => write!(f, "Other({code})"),
        }
    }
}

impl PaperError {
    /// The stable server or client code.
    pub fn code(&self) -> &str {
        match self {
            PaperError::SignedOut => "signed_out",
            PaperError::Offline => "offline",
            PaperError::Server { code, .. } | PaperError::Other { code, .. } => code,
        }
    }
}

pub(crate) fn paper_error(error: ClientError) -> PaperError {
    match error {
        ClientError::SignedOut | ClientError::DeviceRevoked => PaperError::SignedOut,
        ClientError::Server {
            status: 401, code, ..
        } if code == "invalid_token" => PaperError::SignedOut,
        ClientError::Network(_) => PaperError::Offline,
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
        } => PaperError::Server {
            status,
            code,
            message,
        },
        error @ (ClientError::DeviceKeyMissing | ClientError::InstallInUse) => PaperError::Other {
            code: "device_not_registered".into(),
            message: error.to_string(),
        },
        ClientError::Account(message) | ClientError::Other(message) => PaperError::Other {
            code: "unreadable".into(),
            message,
        },
    }
}

fn unreadable() -> PaperError {
    PaperError::Other {
        code: "unreadable".into(),
        message: "Buwiz answered in a way Buwiz Forms could not read.".into(),
    }
}

impl Submitter {
    /// Create the account row for a TIN. Unlike the older Activate helper,
    /// this verification path keeps the server's sentence exactly, because
    /// the create-and-verify sheet shows it in place. The list cache is
    /// invalidated after a create, a conflict saying the account already
    /// holds the TIN, or an offline answer whose POST may still have landed.
    pub async fn create_account_tax_profile(
        &self,
        kind: crate::tins::TinKind,
        tin: &crate::wire::TinKey,
        registered_name: &str,
        trade_name: Option<&str>,
    ) -> Result<AccountTin, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let registered_name = registered_name.trim();
        let trade_name = trade_name.map(str::trim).filter(|name| !name.is_empty());
        if registered_name.is_empty() {
            return Err(PaperError::Other {
                code: "name_missing".into(),
                message: "Enter the registered name exactly as it appears on your document.".into(),
            });
        }
        let root = tin.root();
        let dashed = format!(
            "{}-{}-{}-{}",
            &root[..3],
            &root[3..6],
            &root[6..],
            tin.branch()
        );
        let mut body = serde_json::json!({
            "kind": kind.wire(),
            "tin": dashed,
            "registered_name": registered_name,
        });
        if let Some(trade_name) = trade_name {
            body["trade_name"] = Value::from(trade_name);
        }
        let added = self
            .bearer_send(reqwest::Method::POST, PROFILE_PATH, Some(&body))
            .await
            .map_err(paper_error);
        if added.as_ref().map_or_else(
            |error| {
                matches!(
                    error.code(),
                    "tin_already_active"
                        | "tin_already_added"
                        | "claim_already_pending"
                        | "offline"
                )
            },
            |_| true,
        ) {
            self.tins.invalidate();
        }
        let answer = added?;
        let row = AccountTin::parse(&answer["profile"]).ok_or_else(unreadable)?;
        if row.id.is_empty() {
            return Err(unreadable());
        }
        Ok(row)
    }

    /// One profile row with its verification object.
    pub async fn account_tax_profile(&self, id: &str) -> Result<AccountTaxProfile, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let body = self
            .bearer_get(&format!("{PROFILE_PATH}/{id}"))
            .await
            .map_err(paper_error)?;
        AccountTaxProfile::parse(&body["profile"]).ok_or_else(unreadable)
    }

    /// Add or replace one paper. The server sniffs the bytes and decides
    /// their type; `content_type` is transport metadata only.
    pub async fn put_account_tax_profile_document(
        &self,
        id: &str,
        paper: &TaxProfilePaper,
    ) -> Result<TaxProfileDocument, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        if !verification_paper_kind(&paper.kind) {
            return Err(invalid_paper_kind());
        }
        if paper.bytes.len() > MAX_PAPER_BYTES {
            return Err(PaperError::Other {
                code: "file_too_big".into(),
                message: "Each photo or PDF can be 10 MB at most.".into(),
            });
        }
        let filename = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("filename", &paper.filename)
            .finish();
        let body = self
            .bearer_bytes(
                reqwest::Method::PUT,
                &format!("{PROFILE_PATH}/{id}/documents/{}?{filename}", paper.kind),
                paper.bytes.clone(),
                &paper.content_type,
            )
            .await
            .map_err(paper_error)?;
        TaxProfileDocument::parse(&body["document"]).ok_or_else(unreadable)
    }

    /// Remove one paper. On an unverified row any draft paper may be
    /// removed; on pending and needs-fix rows the server's `file_required`
    /// sentence decides and is passed through.
    pub async fn delete_account_tax_profile_document(
        &self,
        id: &str,
        kind: &str,
    ) -> Result<(), PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        if !verification_paper_kind(kind) {
            return Err(invalid_paper_kind());
        }
        self.bearer_send(
            reqwest::Method::DELETE,
            &format!("{PROFILE_PATH}/{id}/documents/{kind}"),
            None,
        )
        .await
        .map_err(paper_error)?;
        Ok(())
    }

    /// Delete the caller's own tax-profile row. Papers, phone links and
    /// sharing asks go with it; the server answers 204 for the statuses it
    /// allows and 409 `claim_not_deletable` for the others. A deletion or a
    /// 404 (which can mean another account's row) makes the next TIN list
    /// read ask the server.
    pub async fn delete_account_tax_profile(&self, id: &str) -> Result<(), PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let deleted = self
            .bearer_send(
                reqwest::Method::DELETE,
                &format!("{PROFILE_PATH}/{id}"),
                None,
            )
            .await
            .map_err(paper_error);
        if deleted.is_ok() || matches!(&deleted, Err(PaperError::Server { status: 404, .. })) {
            self.tins.invalidate();
        }
        deleted?;
        Ok(())
    }

    /// Send the row for review. A `409 claim_already_pending` is success:
    /// the row is already in review, as the account design says. A `trade_name`
    /// left out is unchanged; when sent, empty means none.
    pub async fn send_account_tax_profile_for_review(
        &self,
        id: &str,
        registered_name: Option<&str>,
        trade_name: Option<&str>,
    ) -> Result<AccountTaxProfile, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let mut body = serde_json::json!({});
        if let Some(registered_name) = registered_name {
            body["registered_name"] = Value::from(registered_name.trim());
        }
        if let Some(trade_name) = trade_name {
            // A missing field is unchanged; null or "" is explicitly none.
            body["trade_name"] = Value::from(trade_name.trim());
        }
        let path = format!("{PROFILE_PATH}/{id}/send-for-review");
        let sent = self
            .bearer_send(reqwest::Method::POST, &path, Some(&body))
            .await
            .map_err(paper_error);
        match sent {
            Ok(answer) => AccountTaxProfile::parse(&answer["profile"]).ok_or_else(unreadable),
            Err(error) if error.code() == "claim_already_pending" => {
                self.account_tax_profile(id).await
            }
            Err(error) => Err(error),
        }
    }

    /// Make the row's one live phone hand-off link. `kinds` empty lets the
    /// server choose the row's missing required kinds.
    pub async fn create_account_tax_profile_handoff(
        &self,
        id: &str,
        kinds: &[String],
    ) -> Result<TaxProfileHandoff, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let body = if kinds.is_empty() {
            serde_json::json!({})
        } else {
            serde_json::json!({"kinds": kinds})
        };
        let answer = self
            .bearer_send(
                reqwest::Method::POST,
                &format!("{PROFILE_PATH}/{id}/handoff"),
                Some(&body),
            )
            .await
            .map_err(paper_error)?;
        let handoff = TaxProfileHandoff::parse(&answer["handoff"]);
        handoff.url.clone().map(|_| handoff).ok_or_else(unreadable)
    }

    /// Poll only the hand-off endpoint while its QR is shown. This call has
    /// its own server limit and carries `received`, so the profile endpoint
    /// need not be polled for the phone's progress.
    pub async fn account_tax_profile_handoff(
        &self,
        id: &str,
    ) -> Result<TaxProfileHandoff, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let answer = self
            .bearer_get(&format!("{PROFILE_PATH}/{id}/handoff"))
            .await
            .map_err(paper_error)?;
        let handoff = TaxProfileHandoff::parse(&answer["handoff"]);
        handoff
            .state
            .clone()
            .map(|_| handoff)
            .ok_or_else(unreadable)
    }

    /// Test-only mock-server hook: move one row to a review state so UI proof can show it.
    pub async fn test_set_account_tax_profile_state(
        &self,
        id: &str,
        state: &str,
        message: Option<&str>,
    ) -> Result<AccountTaxProfile, PaperError> {
        if self.login().is_none() {
            return Err(PaperError::SignedOut);
        }
        let body = serde_json::json!({"state": state, "message": message});
        let answer = self
            .bearer_send(
                reqwest::Method::POST,
                &format!("{PROFILE_PATH}/{id}/test-state"),
                Some(&body),
            )
            .await
            .map_err(paper_error)?;
        AccountTaxProfile::parse(&answer["profile"]).ok_or_else(unreadable)
    }

    /// Upload every paper of `papers`, then send the row for review and
    /// answer the row as it stands. A failure after some writes leaves those
    /// drafts on the server; retrying replaces them, never duplicates them.
    pub async fn send_account_tax_profile_papers(
        &self,
        id: &str,
        registered_name: &str,
        papers: &[TaxProfilePaper],
    ) -> Result<AccountTaxProfile, PaperError> {
        for paper in papers {
            self.put_account_tax_profile_document(id, paper).await?;
        }
        self.send_account_tax_profile_for_review(id, Some(registered_name), None)
            .await
    }
}

/// Whether the row's status means papers and the hand-off are still open.
pub fn verification_open(status: &TinStatus) -> bool {
    matches!(
        status,
        TinStatus::Unverified | TinStatus::Pending | TinStatus::NeedsFix
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testkit::{Answer, serve, submitter};
    use crate::tins::{Next, TinStatus};

    fn detailed(status: &str) -> Value {
        json!({
            "id": "row-1",
            "tin": "123-456-789-00000",
            "registered_name": "SANTOS, ANA MARIE",
            "status": status,
            "can_send": false,
            "next": if status == "pending" { "wait" } else { "fix" },
            "message": "The row's sentence.",
            "verification": {
                "required": ["tin_id", "selfie"],
                "required_if_company": ["authority"],
                "documents": [{"kind":"tin_id","filename":"id.png","content_type":"image/png","size_bytes":81234,"sha256":"abc"}],
                "fix": {"reasons":[{"code":"blurry","label":"Blurry photo","message":"A photo is too blurry to read."}],"note":"Retake it in daylight."}
            }
        })
    }

    #[test]
    fn a_detailed_profile_reads_documents_fix_reasons_and_the_row_id() {
        let profile = AccountTaxProfile::parse(&detailed("needs_fix")).unwrap();
        assert_eq!(profile.row.id, "row-1");
        assert_eq!(profile.row.status, TinStatus::NeedsFix);
        assert_eq!(profile.row.next, Next::Fix);
        assert_eq!(profile.verification.required, ["tin_id", "selfie"]);
        assert_eq!(profile.verification.required_if_company, ["authority"]);
        assert_eq!(profile.verification.documents[0].kind, "tin_id");
        assert_eq!(profile.verification.fix_reasons[0].code, "blurry");
        assert_eq!(
            profile.verification.fix_note.as_deref(),
            Some("Retake it in daylight.")
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn claim_already_pending_is_read_back_as_already_in_review() {
        let (url, seen) = serve(|seen| {
            if seen.method == "POST" && seen.path == "/api/tax-profiles/row-1/send-for-review" {
                Answer::json(
                    409,
                    &json!({"error":{"code":"claim_already_pending","message":"This TIN is already in review."}}),
                )
            } else if seen.method == "GET" && seen.path == "/api/tax-profiles/row-1" {
                Answer::json(200, &json!({"profile": detailed("pending")}))
            } else {
                Answer::json(
                    500,
                    &json!({"error":{"code":"unexpected","message":"Unexpected request."}}),
                )
            }
        });
        let app = submitter(&url, true, Vec::new());
        let profile = app
            .send_account_tax_profile_for_review("row-1", Some("SANTOS, ANA MARIE"), None)
            .await
            .unwrap();
        assert_eq!(profile.row.status, TinStatus::Pending);
        assert_eq!(profile.row.next, Next::Wait);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/api/tax-profiles/row-1/send-for-review");
        assert_eq!(seen[1].method, "GET");
        assert_eq!(seen[1].path, "/api/tax-profiles/row-1");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn row_deletion_accepts_204_and_keeps_claim_not_deletable() {
        let answers = std::sync::Arc::new(std::sync::Mutex::new(vec![
            Answer {
                status: 204,
                headers: Vec::new(),
                body: String::new(),
            },
            Answer::json(
                409,
                &json!({"error":{"code":"claim_not_deletable","message":"This TIN cannot be removed while it is active."}}),
            ),
        ]));
        let (url, seen) = serve(move |seen| {
            assert_eq!(seen.method, "DELETE");
            assert_eq!(seen.path, "/api/tax-profiles/row-1");
            answers.lock().unwrap().remove(0)
        });
        let app = submitter(&url, true, Vec::new());
        app.delete_account_tax_profile("row-1").await.unwrap();
        let error = app.delete_account_tax_profile("row-1").await.unwrap_err();
        assert_eq!(error.code(), "claim_not_deletable");
        assert_eq!(
            error.to_string(),
            "This TIN cannot be removed while it is active."
        );
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn paper_writes_are_raw_bytes_and_a_refusal_keeps_the_servers_sentence() {
        let (url, seen) = serve(|seen| {
            if seen.method == "PUT"
                && seen
                    .path
                    .starts_with("/api/tax-profiles/row-1/documents/tin_id")
            {
                Answer::json(
                    200,
                    &json!({"document":{"kind":"tin_id","filename":"id.png","content_type":"image/png","size_bytes":3,"sha256":"abc"}}),
                )
            } else if seen.method == "DELETE"
                && seen.path == "/api/tax-profiles/row-1/documents/tin_id"
            {
                Answer::json(
                    409,
                    &json!({"error":{"code":"file_required","message":"This paper is required while the row is in review."}}),
                )
            } else {
                Answer::json(
                    500,
                    &json!({"error":{"code":"unexpected","message":"Unexpected request."}}),
                )
            }
        });
        let app = submitter(&url, true, Vec::new());
        app.put_account_tax_profile_document(
            "row-1",
            &TaxProfilePaper {
                kind: "tin_id".into(),
                filename: "id.png".into(),
                content_type: "image/png".into(),
                bytes: vec![1, 2, 3],
            },
        )
        .await
        .unwrap();
        let error = app
            .delete_account_tax_profile_document("row-1", "tin_id")
            .await
            .unwrap_err();
        assert_eq!(error.code(), "file_required");
        assert_eq!(
            error.to_string(),
            "This paper is required while the row is in review."
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].header("content-type"), Some("image/png"));
        assert_eq!(seen[0].body.as_bytes(), &[1, 2, 3]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn paper_writes_and_removals_refuse_a_kind_outside_the_api_before_any_call() {
        let (url, seen) = serve(|_seen| {
            Answer::json(
                500,
                &json!({"error":{"code":"unexpected","message":"Unexpected request."}}),
            )
        });
        let app = submitter(&url, true, Vec::new());
        let bad_put = app
            .put_account_tax_profile_document(
                "row-1",
                &TaxProfilePaper {
                    kind: "../selfie".into(),
                    filename: "id.png".into(),
                    content_type: "image/png".into(),
                    bytes: vec![1],
                },
            )
            .await
            .unwrap_err();
        assert_eq!(bad_put.code(), "wrong_documents");
        let bad_delete = app
            .delete_account_tax_profile_document("row-1", "selfie/../../x")
            .await
            .unwrap_err();
        assert_eq!(bad_delete.code(), "wrong_documents");
        assert!(seen.lock().unwrap().is_empty(), "no call was made");
    }
}
