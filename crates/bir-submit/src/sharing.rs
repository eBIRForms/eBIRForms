//! Sharing invites addressed to the signed-in account (`GET /api/invites`).
//! A practice account's 403 is an empty list, because store reviewers must
//! never see an error for a screen that simply has nothing shared to it.

use serde_json::Value;

use crate::client::Submitter;
use crate::verification::{PaperError, paper_error};

pub(crate) const INVITES_PATH: &str = "/api/invites";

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
        message: "Buwiz answered in a way eBIRForms could not read.".into(),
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
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::sharing::{AccountInvite, AccountInvites, unreadable_invite_log};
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
