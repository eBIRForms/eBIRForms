//! Mail: the BIR's letters in the mail box of a verified TIN, as the Buwiz
//! account gives them and this device keeps them.

use bir_core::bir_submit::client::FileName;
use bir_core::bir_submit::{ClientError, TinKey};
use bir_core::confirmation_sync::{AccountConfirmationSyncCause, AccountConfirmationSyncOutcome};
use bir_core::db::{AccountConfirmation, Database, MailContents, ReturnWithoutLetter};
use bir_core::forms::registry::find_form;
use bir_core::mail::{MailPeriod, form_code, read_period};
use gpui_shell::{HostArguments, HostError, HostModule, HostResult, HostValue};
use serde_json::{Value, json};

use crate::account_confirmations_module::{
    AccountScope, NoMail, confirmation_with_mail, current_scope,
};
use crate::bir_module::{open_database_slot, serialize, to_json, with_database, with_reader};

pub const DECLARATIONS: &str = r#"
export interface MailBranch {
    /** This account's own row for the TIN and branch. */
    profile_id: string;
    /** The branch code, five digits. */
    code: string;
    /** What this account's row calls it; the page shows its own name where it has one. */
    name: string;
    /** The branch in one short name: "Head office", its own name, or "Branch 00003". */
    label: string;
    access: "own" | "lent";
}
/** The mail box of one TIN; its branches are a filter inside it. */
export interface MailBox {
    /** The nine digits, as 000-123-453. */
    tin: string;
    /** The head office's name, else the first branch's. */
    name: string;
    address: string;
    /** A test TIN: test letters only. */
    test: boolean;
    branches: MailBranch[];
}
export interface MailState {
    /** False: the page shows no Mail anywhere. */
    on: boolean;
    /** The first letters are here; until then an empty box says that they are on their way. */
    ready: boolean;
    /** Letters nobody of this account has read. */
    new_count: number;
    /** Another number whenever boxes, letters, read marks or waiting returns differ from before. */
    revision: number;
    boxes: MailBox[];
    /** Unix seconds of the server's last complete answer; null before the first. */
    checked_at: number | null;
    /** The last try failed: what is here is from the time before. */
    stale: boolean;
}
/** What a letter or a waiting return is for; month, quarter and day only where the kind has them. */
export interface MailPeriod {
    kind: "month" | "quarter" | "year" | "day";
    year: number;
    month: number | null;
    quarter: number | null;
    day: number | null;
}
export interface MailLetter {
    id: string;
    profile_id: string;
    /** With the branch, as 000-123-453-00000. */
    tin: string;
    file_name: string | null;
    /** The form's code, as "1601C"; null when the letter names none. */
    form: string | null;
    /** Its title in the app's form library. */
    form_name: string | null;
    /** Null when the letter names none, or one that does not read. */
    period: MailPeriod | null;
    /** The letter is for an amended return. */
    amended: boolean;
    /** Unix seconds when the BIR got the return; null when the letter does not say it. */
    bir_received_at: number | null;
    /** Unix seconds when the letter came in. */
    received_at: number;
    stored_at: number;
    access: "own" | "lent";
    /** A test letter, not from the BIR. */
    test: boolean;
    is_new: boolean;
    /** The text is on this device: it opens without a connection. */
    text_here: boolean;
}
export interface MailLetterText {
    from: string | null;
    to: string | null;
    date: string | null;
    subject: string | null;
    /** The letter as plain text, without links and pictures. */
    text: string;
}
/** A sent return whose letter has not come yet, as long as the app waits for it. */
export interface MailWaiting {
    /** With the branch, as 000-123-453-00000. */
    tin: string;
    form: string;
    /** The form's title in the app's form library. */
    form_name: string | null;
    period: MailPeriod | null;
    amended: boolean;
    /** Unix seconds; null when the return does not say it. */
    sent_at: number | null;
    /** As in ReturnRow: opens exactly this return. */
    return_key: number | null;
}
export function mail_state(): MailState;
/** Every letter in a box, the newest first: by the time the BIR got the return, else by the time the letter came in. */
export function list_mail(): MailLetter[];
/** Sent returns without a letter, only of branches with a box, the last sent first. */
export function mail_waiting(): MailWaiting[];
/** Fetches the letter the first time and keeps it on this device. Does not mark it read. Throws the sentence to show. */
export function open_mail_letter(id: string): Promise<MailLetterText>;
/** Read at once on this device; the account hears it with the next check. */
export function mark_mail_read(ids: string[]): void;
/** Asks the server for new letters, at most once a minute. A failed try is no error: `stale` says it. */
export function check_mail(): Promise<void>;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("mail_state", |_| mail_state())
        .function("list_mail", |_| list_mail())
        .function("mail_waiting", |_| mail_waiting())
        .async_function("open_mail_letter", open_mail_letter)
        .function("mark_mail_read", mark_mail_read)
        .async_function("check_mail", |_| check_mail())
}

/// The page's sentences for a letter that cannot be shown.
const GONE: &str = "This letter is no longer here.";
const OFFLINE: &str = "This letter opens when you are online again.";
const LATER: &str = "This letter cannot be opened now. Try again in a few minutes.";

fn host_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

/// What Mail holds for the signed-in account; `None` while it is off.
fn contents(db: &Database) -> Result<Option<MailContents>, HostError> {
    let Some(scope) = current_scope()? else {
        return Ok(None);
    };
    let contents = db
        .mail_contents(&scope.server_url, &scope.account_key, chrono::Utc::now())
        .map_err(host_error)?;
    Ok(contents.mail.on.then_some(contents))
}

/// What a letter or a sent return is about, from the form and period parts of
/// its file name.
struct Subject {
    form: Option<String>,
    form_name: Option<&'static str>,
    period: Option<MailPeriod>,
    amended: bool,
}

impl Subject {
    fn read(form_type: Option<&str>, period: Option<&str>) -> Self {
        let form = form_type.and_then(form_code);
        let (period, amended) = match (&form, period) {
            (Some(form), Some(period)) => read_period(form, period),
            _ => (None, false),
        };
        Self {
            form_name: form.as_deref().and_then(find_form).map(|known| known.title),
            form,
            period,
            amended,
        }
    }
}

fn mail_state() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let contents = with_reader(contents)?;
    let mail = contents.as_ref().map(|contents| &contents.mail);
    let new_letters = |contents: &MailContents| {
        let new = contents.letters.iter().filter(|letter| letter.is_new);
        new.count()
    };
    serialize(&json!({
        "on": mail.is_some(),
        "ready": mail.is_some_and(|mail| mail.unwalked_rows().is_empty()),
        "new_count": contents.as_ref().map_or(0, new_letters),
        "revision": contents.as_ref().map_or(0, MailContents::revision),
        "boxes": mail.map(|mail| mail.boxes.as_slice()).unwrap_or_default(),
        "checked_at": mail.and_then(|mail| mail.checked_at),
        "stale": mail.is_some_and(|mail| mail.failed_at.is_some()),
    }))
}

fn letter_json(letter: &AccountConfirmation) -> Value {
    let subject = Subject::read(letter.form_type.as_deref(), letter.period.as_deref());
    json!({
        "id": letter.id,
        "profile_id": letter.profile_id,
        "tin": letter.tin,
        "file_name": letter.file_name.as_deref().filter(|name| !name.is_empty()),
        "form": subject.form,
        "form_name": subject.form_name,
        "period": subject.period,
        // The return that has the letter's ticket knows better than the name.
        "amended": letter.amended.unwrap_or(subject.amended),
        "bir_received_at": letter.bir_received_at,
        "received_at": letter.received_at,
        "stored_at": letter.stored_at,
        "access": letter.access,
        "test": letter.test,
        "is_new": letter.is_new,
        "text_here": letter.raw_fetched_at.is_some(),
    })
}

fn list_mail() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let contents = with_reader(contents)?;
    let letters = contents
        .map(|contents| contents.letters)
        .unwrap_or_default();
    serialize(&letters.iter().map(letter_json).collect::<Vec<_>>())
}

fn waiting_json(db: &Database, sent: &ReturnWithoutLetter) -> Option<Value> {
    let name = FileName::parse(&sent.file_name)?;
    let tin = TinKey::parse(&name.tin)?;
    let subject = Subject::read(Some(&name.form), Some(&name.period));
    Some(json!({
        "tin": bir_core::naming::Tin::dashed_display(&format!("{}{}", tin.root(), tin.branch())),
        "form": subject.form.unwrap_or(name.form),
        "form_name": subject.form_name,
        "period": subject.period,
        "amended": sent.amended,
        "sent_at": sent.sent_at,
        "return_key": db.draft_period_column(sent.draft_id).ok().flatten(),
    }))
}

fn mail_waiting() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    with_reader(|db| {
        let contents = contents(db)?;
        let waiting = contents
            .map(|contents| contents.waiting)
            .unwrap_or_default();
        let rows = waiting.iter().filter_map(|sent| waiting_json(db, sent));
        serialize(&rows.collect::<Vec<_>>())
    })
}

fn letter_error(error: NoMail) -> HostError {
    HostError::new(match error {
        NoMail::NotHere | NoMail::Refused(ClientError::Server { status: 404, .. }) => GONE,
        NoMail::Refused(ClientError::Network(_)) => OFFLINE,
        NoMail::Refused(_) => LATER,
        NoMail::Other(error) => return error,
    })
}

fn letter_text(letter: &AccountConfirmation, raw: &[u8]) -> HostResult {
    let parts = bir_core::confirmations::parse_account_confirmation_raw(raw)
        .map_err(|_| HostError::new(LATER))?;
    serialize(&json!({
        "from": parts.from.filter(|_| !letter.test),
        "to": parts.to,
        "date": parts.date,
        "subject": parts.subject,
        "text": parts.body_text,
    }))
}

/// The account whose letters are read. Signed out, there is none to open.
fn letter_scope() -> Result<AccountScope, HostError> {
    current_scope()?.ok_or_else(|| HostError::new(GONE))
}

fn read_letter(scope: &AccountScope, id: &str) -> HostResult {
    let (letter, raw) = confirmation_with_mail(scope, id).map_err(letter_error)?;
    letter_text(&letter, &raw)
}

fn open_mail_letter(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    let id = arguments.string(0)?.to_owned();
    let scope = letter_scope()?;
    crate::cloud_account::spawn_account("mail-letter", move || read_letter(&scope, &id))
}

fn mark_mail_read(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let ids: Vec<String> = serde_json::from_value(to_json(arguments.value(0)?))
        .map_err(|_| HostError::new("ids must be a list of texts"))?;
    with_database(|db| {
        if let Some(scope) = current_scope()? {
            db.mark_mail_read(&scope.server_url, &scope.account_key, &ids)
                .map_err(host_error)?;
        }
        Ok(HostValue::Null)
    })
}

fn check_mail() -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    let db = open_database_slot()?;
    crate::cloud_account::spawn_account("mail-check", move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(host_error)?;
        let outcome = runtime.block_on(bir_core::confirmation_sync::sync_account_confirmations(
            db,
            AccountConfirmationSyncCause::Mail,
        ));
        if let AccountConfirmationSyncOutcome::Failed(error) = outcome {
            tracing::warn!("Mail: the check failed: {error}");
        }
        Ok(HostValue::Null)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use bir_core::bir_submit::{BirConfirmation, MailAccess, MailBoxes};

    use super::*;

    /// An account reads the letters of one branch, lent to it by the owner.
    pub(crate) fn lend_mail(db: &Database, tin: &str, branch: &str) {
        let boxes = serde_json::from_value(json!({ "boxes": [{
            "tin": tin,
            "address": "client@buwiz.com",
            "branches": [{ "profile_id": "row-1", "code": branch, "access": "lent" }],
        }] }));
        db.store_mail_answer("server", "account", Some(&boxes.unwrap()), 0)
            .unwrap();
    }

    pub(crate) fn switch_mail_off(db: &Database) {
        db.store_mail_answer("server", "account", None, 0).unwrap();
    }

    pub(crate) const SERVER: &str = "https://buwiz.example.test";
    pub(crate) const ACCOUNT: &str = "user-1";

    /// A signed-in account and an empty database.
    pub(crate) fn sign_in() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        crate::bir_module::use_ephemeral_database();
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: SERVER.into(),
            access_token: "access".into(),
            refresh_token: "refresh".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: ACCOUNT.into(),
            email: Some("filer@example.test".into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        bir_core::account_session::cache_owner(bir_core::account_session::OwnerKey::of(&stored));
        folder
    }

    /// The boxes of the account: its own head office and a client's.
    fn boxes() -> MailBoxes {
        let branch = |row: &str, access: &str| {
            json!({ "profile_id": row, "code": "00000", "name": "Santos Bakery",
                    "label": "Head office", "access": access })
        };
        serde_json::from_value(json!({
            "boxes": [
                { "tin": "123-456-788", "name": "Santos Bakery", "address": "123456788@buwiz.com",
                  "test": false, "branches": [branch("row-1", "own")] },
                { "tin": "000-222-111", "name": "Reyes Hardware", "address": "000222111@buwiz.com",
                  "test": false, "branches": [branch("row-2", "lent")] },
            ],
        }))
        .unwrap()
    }

    fn now() -> i64 {
        chrono::Utc::now().timestamp()
    }

    pub(crate) fn letter(id: &str, received_at: i64) -> BirConfirmation {
        BirConfirmation {
            id: id.into(),
            profile_id: "row-1".into(),
            tin: "123-456-788-00000".into(),
            file_name: Some("12345678800000-1601Cv2018-112026.xml".into()),
            form_type: Some("1601Cv2018".into()),
            period: Some("112026".into()),
            bir_received_at: Some(received_at - 60),
            received_at,
            stored_at: received_at + 1,
            size_bytes: 600,
            ticket: None,
            sent_through_share: false,
            access: MailAccess::Own,
            test: false,
            is_new: true,
        }
    }

    /// A test letter that somebody wrote.
    fn typed_letter(received_at: i64) -> BirConfirmation {
        BirConfirmation {
            file_name: Some(String::new()),
            form_type: None,
            period: None,
            bir_received_at: None,
            test: true,
            ..letter("typed", received_at)
        }
    }

    /// Mail is on and holds these letters.
    fn fill(letters: &[BirConfirmation]) {
        with_database(|db| {
            db.store_mail_answer(SERVER, ACCOUNT, Some(&boxes()), now())
                .unwrap();
            db.store_mail_letters(SERVER, ACCOUNT, letters).unwrap();
            db.end_mail_walk(SERVER, ACCOUNT).unwrap();
            Ok(())
        })
        .unwrap();
    }

    fn told(answer: HostResult) -> Value {
        to_json(&answer.unwrap())
    }

    fn arguments(value: Value) -> HostArguments {
        HostArguments::new([crate::bir_module::json(value)])
    }

    /// The page gets it from a thread of its own, which does not see this test's database.
    fn open(id: &str) -> Result<Value, String> {
        letter_scope()
            .and_then(|scope| read_letter(&scope, id))
            .map(|text| to_json(&text))
            .map_err(|error| error.message().to_owned())
    }

    #[test]
    fn there_is_no_mail_until_the_server_has_switched_it_on() {
        if crate::test_isolation::isolate() {
            return;
        }
        let off = json!({ "on": false, "ready": false, "new_count": 0, "revision": 0,
                          "boxes": [], "checked_at": null, "stale": false });
        let _folder = sign_in();
        let nothing = || {
            assert_eq!(told(mail_state()), off);
            assert_eq!(told(list_mail()), json!([]));
            assert_eq!(told(mail_waiting()), json!([]));
        };
        nothing();
        fill(&[letter("a", now())]);
        assert_eq!(told(mail_state())["on"], true);
        with_database(|db| {
            db.store_mail_answer(SERVER, ACCOUNT, None, now()).unwrap();
            Ok(())
        })
        .unwrap();
        nothing();
        fill(&[]);
        assert_eq!(told(list_mail())[0]["id"], "a");
        bir_core::account_session::clear_stored().unwrap();
        nothing();
        assert_eq!(open("a").unwrap_err(), GONE);
    }

    #[test]
    fn the_page_gets_the_boxes_and_each_letter_in_parts() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        let now = now();
        fill(&[
            BirConfirmation {
                period: Some("112026V1".into()),
                ..letter("own", now - 100)
            },
            BirConfirmation {
                profile_id: "row-2".into(),
                access: MailAccess::Lent,
                is_new: false,
                tin: "000-222-111-00000".into(),
                form_type: Some("2550Qv2024".into()),
                period: Some("122026Q3V2".into()),
                ..letter("lent", now - 200)
            },
            typed_letter(now - 300),
        ]);
        with_database(|db| {
            // The return that has its ticket is not an amended one.
            db.note_mail_amended(SERVER, ACCOUNT, "own", false).unwrap();
            db.store_account_confirmation_raw(SERVER, ACCOUNT, "own", b"mail")
                .unwrap();
            Ok(())
        })
        .unwrap();

        let state = told(mail_state());
        assert_eq!(
            (&state["on"], &state["ready"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(
            (&state["new_count"], &state["stale"]),
            (&json!(2), &json!(false))
        );
        assert!(state["checked_at"].as_i64().unwrap() >= now);
        assert_eq!(
            state["boxes"][1],
            json!({ "tin": "000-222-111", "name": "Reyes Hardware",
                    "address": "000222111@buwiz.com", "test": false,
                    "branches": [{ "profile_id": "row-2", "code": "00000",
                                   "name": "Santos Bakery", "label": "Head office",
                                   "access": "lent" }] })
        );

        let letters = told(list_mail());
        assert_eq!(
            letters[0],
            json!({
                "id": "own", "profile_id": "row-1", "tin": "123-456-788-00000",
                "file_name": "12345678800000-1601Cv2018-112026.xml",
                "form": "1601C", "form_name": find_form("1601C").unwrap().title,
                "period": { "kind": "month", "year": 2026, "month": 11, "quarter": null, "day": null },
                "amended": false,
                "bir_received_at": now - 160, "received_at": now - 100, "stored_at": now - 99,
                "access": "own", "test": false, "is_new": true, "text_here": true,
            })
        );
        assert_eq!(letters[1]["form"], "2550Q");
        assert_eq!(letters[1]["period"]["quarter"], 3);
        assert_eq!(letters[1]["amended"], true, "its name says so");
        assert_eq!(
            (&letters[1]["access"], &letters[1]["is_new"]),
            (&json!("lent"), &json!(false))
        );
        for empty in [
            "file_name",
            "form",
            "form_name",
            "period",
            "bir_received_at",
        ] {
            assert_eq!(letters[2][empty], Value::Null, "{empty}");
        }
        assert_eq!(
            (&letters[2]["test"], &letters[2]["amended"]),
            (&json!(true), &json!(false))
        );

        let before = state["revision"].clone();
        mark_mail_read(&arguments(json!(["own", "elsewhere"]))).unwrap();
        let state = told(mail_state());
        assert_eq!(state["new_count"], 1);
        assert_ne!(state["revision"], before);
        assert!(mark_mail_read(&arguments(json!("own"))).is_err());
    }

    #[test]
    fn a_return_without_a_letter_names_its_form_and_opens() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        fill(&[]);
        let sent_at = now() - 3600;
        with_database(|db| {
            let data = json!({
                "submission_filename":
                    "12345678800000-1601Cv2018-092026#123456788@buwiz.com#.xml",
                "submitted_at": chrono::DateTime::from_timestamp(sent_at, 0).unwrap().to_rfc3339(),
                "is_amended": true,
            });
            db.conn_for_tests()
                .execute(
                    "INSERT INTO form_drafts
                        (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                     VALUES ('12345678800000', '1601C', 2026, 9, 'M09', 'Submitted', ?1)",
                    [data.to_string()],
                )
                .unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(
            told(mail_waiting()),
            json!([{
                "tin": "123-456-788-00000",
                "form": "1601C",
                "form_name": find_form("1601C").unwrap().title,
                "period": { "kind": "month", "year": 2026, "month": 9, "quarter": null, "day": null },
                "amended": true,
                "sent_at": sent_at,
                "return_key": 9,
            }])
        );
    }

    #[test]
    fn a_letter_opens_as_plain_text_and_stays_new() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        fill(&[letter("a", now()), typed_letter(now())]);
        let mail = concat!(
            "From: BIR <ebirforms-noreply@bir.gov.ph>\r\n",
            "To: 123456788@buwiz.com\r\n",
            "Subject: Tax Return Receipt Confirmation\r\n",
            "Date: Thu, 24 Dec 2026 10:30:00 +0800\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<p>Penalties may be <a href=\"https://example.test/x\">imposed</a>.</p>",
            "<img src=\"https://example.test/pixel.png\">",
        );
        with_database(|db| {
            for id in ["a", "typed"] {
                db.store_account_confirmation_raw(SERVER, ACCOUNT, id, mail.as_bytes())
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();

        let letter = open("a").unwrap();
        assert_eq!(letter["from"], "BIR <ebirforms-noreply@bir.gov.ph>");
        assert_eq!(letter["to"], "123456788@buwiz.com");
        assert_eq!(letter["subject"], "Tax Return Receipt Confirmation");
        assert_eq!(letter["date"], "2026-12-24T10:30:00+08:00");
        assert_eq!(
            letter["text"].as_str().unwrap().trim(),
            "Penalties may be imposed."
        );
        assert_eq!(told(mail_state())["new_count"], 2);
        assert_eq!(open("typed").unwrap()["from"], Value::Null);
        assert_eq!(open("elsewhere").unwrap_err(), GONE);
    }

    #[test]
    fn a_letter_that_cannot_be_fetched_says_why() {
        let answered = |status: u16| {
            NoMail::Refused(ClientError::Server {
                status,
                code: "x".into(),
                message: "x".into(),
                retry_after: None,
            })
        };
        let limited = NoMail::Refused(ClientError::NotATry {
            status: 429,
            code: "rate_limited".into(),
            message: "x".into(),
            wait_until: None,
        });
        for (error, sentence) in [
            (NoMail::NotHere, GONE),
            (answered(404), GONE),
            (NoMail::Refused(ClientError::Network("x".into())), OFFLINE),
            (answered(503), LATER),
            (limited, LATER),
            (NoMail::Other(HostError::new("its own")), "its own"),
        ] {
            assert_eq!(letter_error(error).message(), sentence);
        }
    }
}
