//! The mail boxes of an account: which TINs have one, which letters are
//! unread, and the read marks. The letters themselves come through
//! [`crate::confirmations`].

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{ClientError, Submitter};

const BOXES_PATH: &str = "/api/mail/boxes";
const READ_PATH: &str = "/api/mail/read";

/// The most ids one [`Submitter::mark_mail_read`] carries.
pub const MAIL_READ_LIMIT: usize = 100;

/// Whose letters they are for the account that reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MailAccess {
    /// The account's own verified TIN.
    #[default]
    Own,
    /// Another account lets this one read them.
    Lent,
}

impl MailAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            MailAccess::Own => "own",
            MailAccess::Lent => "lent",
        }
    }
}

/// One branch of a box. `profile_id` is the reading account's own row.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailBranch {
    pub profile_id: String,
    pub code: String,
    #[serde(default)]
    pub name: String,
    /// The branch in one short name.
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub access: MailAccess,
}

/// The mail box of one TIN, its nine digits; the branches are parts of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailBox {
    pub tin: String,
    #[serde(default)]
    pub name: String,
    pub address: String,
    /// A test TIN: it gets test letters only.
    #[serde(default)]
    pub test: bool,
    pub branches: Vec<MailBranch>,
}

/// What the server says while Mail is on.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct MailBoxes {
    #[serde(default)]
    pub boxes: Vec<MailBox>,
    /// Every letter this account has not read, the newest first. `None` when
    /// the server does not say, which is not "none".
    #[serde(default)]
    pub unread: Option<Vec<String>>,
    /// When the newest letter of all boxes was stored, Unix seconds.
    #[serde(default)]
    pub newest_stored_at: Option<i64>,
}

impl std::fmt::Debug for MailBranch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailBranch")
            .field("access", &self.access)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for MailBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailBox")
            .field("test", &self.test)
            .field("branches", &self.branches)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for MailBoxes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailBoxes")
            .field("boxes", &self.boxes)
            .field("unread", &self.unread.as_ref().map(Vec::len))
            .field("newest_stored_at", &self.newest_stored_at)
            .finish()
    }
}

impl Submitter {
    /// The boxes this account reads; `None` while the server has no Mail for
    /// it: switched off, or a server from before Mail (404).
    pub async fn mail_boxes(&self) -> Result<Option<MailBoxes>, ClientError> {
        match self.bearer_get(BOXES_PATH).await {
            Ok(body) => parse_boxes(body),
            Err(ClientError::Server { status: 404, .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Tell the account that these letters are read, at most
    /// [`MAIL_READ_LIMIT`] of them. The server passes over an id this account
    /// may not read.
    pub async fn mark_mail_read(&self, ids: &[String]) -> Result<(), ClientError> {
        let body = json!({ "ids": ids });
        self.bearer_send(reqwest::Method::POST, READ_PATH, Some(&body))
            .await
            .map(|_| ())
    }
}

fn parse_boxes(body: Value) -> Result<Option<MailBoxes>, ClientError> {
    match body.get("on").and_then(Value::as_bool) {
        Some(false) => Ok(None),
        // An answer without boxes must not read as "every box is gone".
        Some(true) if body.get("boxes").is_some_and(Value::is_array) => {
            serde_json::from_value(body).map(Some).map_err(|_| {
                ClientError::Other("unreadable mail boxes answer: a box is malformed".into())
            })
        }
        _ => Err(ClientError::Other(
            "unreadable mail boxes answer: it has no boxes".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    fn answer() -> Value {
        json!({
            "on": true,
            "boxes": [{
                "tin": "000-123-453",
                "name": "Santos Bakery",
                "address": "000123453@buwiz.com",
                "test": false,
                "branches": [
                    {"profile_id": "p1", "code": "00000", "name": "Santos Bakery",
                     "label": "Head office", "access": "own"},
                    {"profile_id": "p2", "code": "00003", "name": "Santos Bakery Cebu",
                     "label": "Santos Bakery Cebu", "access": "lent"}
                ]
            }],
            "unread": ["c1", "c4"],
            "newest_stored_at": 1796900101
        })
    }

    #[tokio::test]
    async fn the_boxes_read_as_the_server_writes_them() {
        let body = answer();
        let (url, seen) = serve(move |_| Answer::json(200, &body));
        let boxes = submitter(&url, true, Vec::new())
            .mail_boxes()
            .await
            .unwrap()
            .expect("Mail is on");
        assert_eq!(boxes.boxes.len(), 1);
        assert_eq!(boxes.boxes[0].address, "000123453@buwiz.com");
        assert_eq!(boxes.boxes[0].name, "Santos Bakery");
        assert_eq!(boxes.boxes[0].branches[0].label, "Head office");
        let access: Vec<MailAccess> = (boxes.boxes[0].branches.iter())
            .map(|branch| branch.access)
            .collect();
        assert_eq!(access, [MailAccess::Own, MailAccess::Lent]);
        assert_eq!(
            boxes.unread.as_deref(),
            Some(&["c1".to_owned(), "c4".to_owned()][..])
        );
        assert_eq!(boxes.newest_stored_at, Some(1796900101));
        let request = seen.lock().unwrap()[0].clone();
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("GET", "/api/mail/boxes")
        );
        assert_eq!(request.header("authorization"), Some("Bearer a"));
        let shown = format!("{boxes:?}");
        for private in ["000-123-453", "000123453", "Santos", "p1", "c1"] {
            assert!(!shown.contains(private), "debug printed {private}");
        }
    }

    #[tokio::test]
    async fn a_server_without_mail_and_a_switched_off_one_say_the_same() {
        let off = json!({"on": false, "boxes": [], "unread": [], "newest_stored_at": null});
        let older = json!({"error": {"code": "not_found", "message": "not found"}});
        for (status, body) in [(200, off), (404, older)] {
            let (url, _) = serve(move |_| Answer::json(status, &body));
            let client = submitter(&url, true, Vec::new());
            assert_eq!(client.mail_boxes().await.unwrap(), None, "{status}");
        }
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_a_failure_and_never_no_boxes() {
        for body in [
            json!({}),
            json!({"on": true}),
            json!({"on": true, "boxes": null}),
            json!({"on": true, "boxes": [{"tin": "000-123-453"}]}),
            json!({"boxes": []}),
        ] {
            assert!(parse_boxes(body.clone()).is_err(), "{body}");
        }
        let bare = json!({"on": true, "boxes": [{
            "tin": "000-123-453", "address": "a@b", "branches": [{"profile_id": "p", "code": "00000"}]
        }]});
        let bare = parse_boxes(bare).unwrap().expect("on");
        assert_eq!(
            bare.unread, None,
            "a server that does not say is not \"none\""
        );
        assert_eq!(bare.boxes[0].branches[0].access, MailAccess::Own);
        assert!(!bare.boxes[0].test);
    }

    #[tokio::test]
    async fn read_marks_go_out_as_a_list_of_ids_and_need_no_answer_body() {
        let (url, seen) = serve(|_| Answer {
            status: 204,
            headers: Vec::new(),
            body: String::new(),
        });
        let client = submitter(&url, true, Vec::new());
        client
            .mark_mail_read(&["c1".into(), "c2".into()])
            .await
            .unwrap();
        let request = seen.lock().unwrap()[0].clone();
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("POST", "/api/mail/read")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&request.body).unwrap(),
            json!({"ids": ["c1", "c2"]})
        );
    }
}
