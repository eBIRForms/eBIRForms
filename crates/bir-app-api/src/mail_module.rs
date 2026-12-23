//! Mail: the BIR's letters in the mail box of a verified TIN, as the Buwiz
//! account gives them and this device keeps them.

use gpui_shell::{HostArguments, HostError, HostModule, HostResult, HostValue};
use serde_json::{Value, json};

use crate::bir_module::serialize;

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

/// What the page says of a letter that is no longer in a box of this account.
const GONE: &str = "This letter is no longer here.";

fn mail_state() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    serialize(&json!({
        "on": false,
        "ready": false,
        "new_count": 0,
        "revision": 0,
        "boxes": [],
        "checked_at": null,
        "stale": false,
    }))
}

fn list_mail() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    serialize(&Vec::<Value>::new())
}

fn mail_waiting() -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    serialize(&Vec::<Value>::new())
}

fn open_mail_letter(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    arguments.string(0)?;
    Ok(async { Err::<HostValue, _>(HostError::new(GONE)) })
}

fn mark_mail_read(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    arguments.value(0)?;
    Ok(HostValue::Null)
}

fn check_mail() -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    crate::account_gate::ensure_unlocked()?;
    Ok(async { Ok(HostValue::Null) })
}
