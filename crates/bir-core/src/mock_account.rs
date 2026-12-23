//! In-memory account server for development. Uses the same small Tokio HTTP stack as the mock relay.
//!
//! It speaks the device flow (`/auth/device/*`), the email-and-code sign-in (`/auth/email/start`, `/resend`, `/verify`),
//! the refresh, `/me`, logout, the device registration (`POST /api/devices`), and the account's TINs
//! (`GET /api/tax-profiles` with its `include` modes and per-sign-in limit, and the app's `POST /api/tax-profiles`, as
//! TRACK-D-CONTRACT.md has them), the BIR's confirmations and Mail ([`mail`]). Every answer is the contract's; nothing
//! is stored once it exits.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Datelike;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

mod mail;

const TTL: Duration = Duration::from_secs(900);
const DEFAULT_EMAIL: &str = "dev@buwiz.local";
/// The first email sign-in's code unless the options say otherwise; each later code (a new request or a Resend) counts
/// up from it: 246810, 246811, … Every code is printed when it is sent.
pub const DEFAULT_CODE: &str = "246810";
/// Wrong codes a request takes before it answers `too_many_attempts`.
const ATTEMPTS: u32 = 5;
/// Codes mailed to one address in an hour (start and resend together) before `too_many_requests` (the contract's shared
/// per-address limit).
const PER_ADDRESS_HOURLY: usize = 5;
/// Start and resend calls one network may make in an hour, answered or not, before `too_many_requests` (#81: 200).
/// The real server also shares one hourly budget among all networks past 100,000 in an hour; it answers the same
/// `too_many_requests`, so the mock does not model it.
pub const START_PER_NETWORK_HOURLY: usize = 200;
/// Verify calls one network may make in an hour, app and web together, before `too_many_requests` (#81: 300; none of
/// them spends a request's try).
pub const VERIFY_PER_NETWORK_HOURLY: usize = 300;
/// The clients the email sign-in serves (a `CLIENTS` entry with scope `app`): the contract's, and the one this app sends.
const APP_CLIENTS: [&str; 2] = ["buwiz-ebirforms", "buwiz-desktop"];
const PLATFORMS: [&str; 6] = ["ios", "ipados", "android", "macos", "windows", "linux"];
/// `GET /api/tax-profiles` calls one sign-in (grant) may make in [`PROFILE_READS_WINDOW`], every mode together.
pub const PROFILE_READS_PER_SIGN_IN: usize = 120;
const PROFILE_READS_WINDOW: Duration = Duration::from_secs(600);
/// `POST /api/tax-profiles` tries one sign-in may make in [`PROFILE_ADDS_WINDOW`], whatever comes of them.
pub const PROFILE_ADDS_PER_SIGN_IN: usize = 10;
const PROFILE_ADDS_WINDOW: Duration = Duration::from_secs(3600);
/// Feed, item and raw confirmation reads one sign-in may make in 10 minutes.
pub const CONFIRMATION_READS_PER_SIGN_IN: usize = 120;
const CONFIRMATION_READS_WINDOW: Duration = Duration::from_secs(600);
/// The largest raw confirmation mail the protocol serves.
pub const RAW_CONFIRMATION_LIMIT: usize = 131_072;
/// One feed page.
pub const CONFIRMATION_PAGE: usize = 50;
/// Ask-to-file calls one sign-in may make in an hour before the sixth is rate limited.
pub const ACCESS_REQUEST_ASKS_PER_SIGN_IN: usize = 5;
const ACCESS_REQUEST_ASKS_WINDOW: Duration = Duration::from_secs(3600);
/// Open asks one asker may hold before `too_many_requests`.
const MAX_OPEN_ASKS_PER_ASKER: usize = 20;
/// Open asks one owner row may hold before the ask is rate limited for a day.
const MAX_OPEN_ASKS_PER_ROW: usize = 50;
/// Live shares one owner row may hold before `too_many_shares`.
const MAX_SHARES_PER_ROW: usize = 20;
/// The server's sentence when a TIN is shared for viewing alone.
const VIEW_ONLY_REFUSAL: &str = "You can view this TIN, but the owner did not allow filing for it.";
/// The server's sentence when a TIN's share has ended.
const SHARE_ENDED_REFUSAL: &str = "Sharing of this TIN with your account has ended.";
/// The unverified TINs an account may hold before `too_many_unverified`.
pub const MAX_UNVERIFIED: usize = 20;
/// The longest registered or trade name, in bytes after trimming.
const MAX_NAME_BYTES: usize = 200;
/// `PUT .../details` writes one sign-in may make in an hour (section 9's limit).
const DETAILS_WRITES_PER_SIGN_IN: usize = 60;
const DETAILS_WRITES_WINDOW: Duration = Duration::from_secs(3600);
/// Test TIN roots: listed with `test_only`, never added from the app.
pub const TEST_ROOTS: [&str; 2] = ["000000000", "111111114"];
/// The Ed25519 public key that signs this mock's relay trust list. The e2e runner pins it in the child app; it is a
/// test key, never production's.
pub const MOCK_TRUST_KEY: &str = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw";
/// The mock relay trust list as a compact JWS, signed by the offline test key whose public half is
/// [`MOCK_TRUST_KEY`]. It names no relay host: this mock exists to prove the account refusal before any submission,
/// not to carry a successful send.
pub const MOCK_TRUST_JWS: &str = "eyJhbGciOiJFZERTQSIsImtpZCI6ImZlODEyYzEyZjNhYjRjZTYiLCJ0eXAiOiJidXdpei10cnVzdCtqd3QifQ.eyJob3N0cyI6W10sInNlYWxpbmdfa2V5cyI6W3sia2lkIjoibW9jay1zZWFsIiwia2VtIjoiREhLRU0oWDI1NTE5LCBIS0RGLVNIQTI1NikiLCJwdWJsaWNfa2V5IjoiQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TURBd01EQXdNREF3TSJ9XSwicmVjZWlwdF9rZXlzIjpbeyJrdHkiOiJPS1AiLCJjcnYiOiJFZDI1NTE5Iiwia2lkIjoiZGJjMjk4MjUxYzUxMzIxYiIsIngiOiJfUmNrT0ZxZ3gxdGstM2pOWUMtaDJaSDk2X2RyRThXTzF3THF5RFhwOWhnIn1dLCJpYXQiOjEsImV4cCI6MjAwMDAwMDAwMH0.gq9ZzabNv9p4aVrB1F-6O0atmV1zgIddFKPONxnyFBuKjzxK4XIxJI9sE81AQ_wFX6zq6l224ZhFnAsav_jACA";
const MOCK_HPKE_JSON: &str = r#"{"keys":[{"kid":"mock-seal","kem":"DHKEM(X25519, HKDF-SHA256)","public_key":"AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM"}]}"#;
const PRACTICE_REFUSAL: &str =
    "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR.";
/// The scope of the BIR app's token: the only one that sees full TINs and may add one.
const SCOPE_APP: &str = "app";

/// How the mock answers the email sign-in.
#[derive(Clone, Debug)]
pub struct MockOptions {
    /// Approve device codes at once as [`DEFAULT_EMAIL`].
    pub auto_approve: bool,
    /// Save a TIN added through the app's `POST /api/tax-profiles` as approved, as if staff approved it at once.
    /// A TIN another account already holds approved or paused still waits unverified.
    pub approve_added_tins: bool,
    /// The first code; each later one (a new request or a Resend) counts up from it, so no two requests share one.
    /// `None`: a new random code each time. Either way it is printed, and [`MockAccount::code_for`] tells a test.
    pub code: Option<String>,
    /// How long a code works (`expires_in`).
    pub code_ttl: Duration,
    /// How long until Resend is allowed (`resend_after`); the contract makes it the code's life.
    pub resend_wait: Duration,
    /// Every code is wrong (to see the wrong-code answer).
    pub wrong_codes: bool,
    /// Every code has expired by the time it is checked.
    pub expired_codes: bool,
    /// The email sign-in is not offered: `/auth/email/*` answers 404 (the app falls back to the browser).
    pub no_email: bool,
    /// Addresses whose accounts are banned (`account_banned` at verify).
    pub banned: Vec<String>,
    /// Addresses whose accounts are practice accounts (`practice` in `/me`, `account_practice` at a send).
    pub practice: Vec<String>,
    /// Leave `practice` out of `/me`, as an older account server does.
    pub omit_practice: bool,
    /// Answer every ticket with a grant, even a practice account's. The fail-closed proof uses this wrong answer.
    pub grant_tickets: bool,
    /// `/auth/email/*` answer a challenge page (HTML, 200), as a rule in front of a server can.
    pub html: bool,
    /// `/auth/email/*` answer the outer rate limit's HTML 429.
    pub html_429: bool,
    /// Start and resend calls per network (client address) an hour ([`START_PER_NETWORK_HOURLY`]); on loopback every
    /// caller is one network, so a test sets it low.
    pub start_per_network: usize,
    /// Verify calls per network an hour ([`VERIFY_PER_NETWORK_HOURLY`]).
    pub verify_per_network: usize,
    /// `/auth/email/verify` answers 503 `busy` (the server's waiting places are full), with `Retry-After`.
    pub busy_verify: bool,
    /// `GET /api/tax-profiles` calls per sign-in in 10 minutes ([`PROFILE_READS_PER_SIGN_IN`]); a test sets it low to
    /// see the `429` with `Retry-After`.
    pub tax_profile_reads: usize,
    /// `POST /api/tax-profiles` tries per sign-in in an hour ([`PROFILE_ADDS_PER_SIGN_IN`]).
    pub tax_profile_adds: usize,
    /// `/api/bir-confirmations` feed, item and raw reads per sign-in in 10 minutes.
    pub confirmation_reads: usize,
    /// Ask-to-file calls per sign-in in an hour ([`ACCESS_REQUEST_ASKS_PER_SIGN_IN`]).
    pub access_request_asks: usize,
    /// The account site the rows' `action` links point at; `None`: this mock's own address.
    pub account_origin: Option<String>,
    /// `(email, TIN, registered name, state)` rows to seed when the server starts. The two automatic
    /// test roots still exist; this is for a proof that needs real-looking invented profiles.
    pub seed_tins: Vec<(String, String, String, TinState)>,
    /// Who the TIN's Buwiz address shows for (`TIN_MAIL`); judged for the
    /// reading account each time a list is answered.
    pub tin_mail: TinMail,
    /// The copy state eligible own rows carry (`copy`).
    pub copy: ConfirmationCopy,
    /// Addresses whose accounts hold a staff role (`tin_mail: staff` shows
    /// the address to them only).
    pub staff: Vec<String>,
    /// `(owner email, TIN root, branch, role, grantee email)` shares live when
    /// the server starts: a file grant and a view grant are the tests' fixtures.
    pub seed_shares: Vec<(String, String, String, String, String)>,
    /// The server has Mail: `/api/mail/*`, and `mail=1` in the confirmations feed. Without it, it is a server from
    /// before Mail. Who Mail is on for is [`MockOptions::tin_mail`].
    pub mail: bool,
    /// `(owner email, TIN root, branch, grantee email)`: whose mail is lent when the server starts.
    pub lend_mail: Vec<(String, String, String, String)>,
    /// The account that gets made-up boxes and letters when the server starts.
    pub mail_demo: Option<String>,
    /// Drop empty strings for the five branch facts instead of keeping them,
    /// as the account server does before buwiz-com#127. A head-office row's
    /// empty string drops either way: only branch rows keep a deliberate blank.
    pub strip_empty_branch_facts: bool,
    /// Where the account, grant and device state is kept across restarts
    /// (`state.json` inside). `None`: everything disappears on exit, the default.
    /// Test builds on loopback only; the binary refuses anything else.
    pub state_dir: Option<std::path::PathBuf>,
}

impl Default for MockOptions {
    fn default() -> Self {
        Self {
            auto_approve: false,
            approve_added_tins: false,
            code: Some(DEFAULT_CODE.into()),
            code_ttl: Duration::from_secs(300),
            resend_wait: Duration::from_secs(300),
            wrong_codes: false,
            expired_codes: false,
            no_email: false,
            banned: Vec::new(),
            practice: Vec::new(),
            omit_practice: false,
            grant_tickets: false,
            html: false,
            html_429: false,
            start_per_network: START_PER_NETWORK_HOURLY,
            verify_per_network: VERIFY_PER_NETWORK_HOURLY,
            state_dir: None,
            busy_verify: false,
            tax_profile_reads: PROFILE_READS_PER_SIGN_IN,
            tax_profile_adds: PROFILE_ADDS_PER_SIGN_IN,
            confirmation_reads: CONFIRMATION_READS_PER_SIGN_IN,
            access_request_asks: ACCESS_REQUEST_ASKS_PER_SIGN_IN,
            account_origin: None,
            seed_tins: Vec::new(),
            tin_mail: TinMail::Off,
            copy: ConfirmationCopy::Off,
            staff: Vec::new(),
            seed_shares: Vec::new(),
            mail: false,
            lend_mail: Vec::new(),
            mail_demo: None,
            strip_empty_branch_facts: false,
        }
    }
}

/// Where a TIN stands on a mock account (a live claim; ended ones are not kept).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TinState {
    /// Approved and not paused: it sends.
    Approved,
    /// Approved, paused by staff.
    Paused,
    /// Papers in review.
    Pending,
    /// Added without papers (the site's "add papers later", or the app's add).
    Unverified,
    /// Sent back for a fix: `(code, sentence)` per reason, and staff's note.
    NeedsFix {
        reasons: Vec<(String, String)>,
        note: Option<String>,
    },
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct User {
    id: String,
    email: String,
}

/// Who the TIN's Buwiz address shows for (`TIN_MAIL`): nobody, accounts with
/// a staff role, or everyone. Mail is on for them too, and for practice
/// accounts at every setting but `Off`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TinMail {
    #[default]
    Off,
    /// Mail for practice accounts alone.
    Test,
    Staff,
    On,
}

/// The mock's copy setting for rows eligible to carry it. The real account
/// keeps one state per TIN; the loopback proof needs only one state at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmationCopy {
    #[default]
    Off,
    On,
    Waiting,
}
struct Device {
    install: Option<String>,
    code: String,
    expires: Instant,
    decision: Option<Option<User>>,
    consumed: bool,
}
struct Grant {
    user: User,
    /// The sign-in this grant belongs to; a refresh keeps it.
    session: String,
    /// The install the sign-in was asked from (`install_id` at its start), if it said one.
    install: Option<String>,
    access: String,
    access_expires: Instant,
    refresh: String,
    refresh_expires: Instant,
    /// `app` for every sign-in the mock makes; another scope only through [`MockAccount::token_with_scope`].
    scope: String,
}
/// One paper metadata row of a claim. Its bytes are never kept: no endpoint
/// returns them, so the mock only needs enough to answer the list.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ClaimDocument {
    kind: String,
    filename: String,
    content_type: String,
    size_bytes: u64,
    sha256: String,
}

/// One live TIN claim of an account.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Claim {
    id: String,
    /// The account's user id.
    account: String,
    /// `personal` or `business`.
    kind: String,
    root: String,
    branch: String,
    registered_name: String,
    /// The row's trade name; empty means none (D24). Older snapshots default it.
    #[serde(default)]
    trade_name: String,
    state: TinState,
    /// When it became active (seconds since the epoch), for `activated_at`.
    activated_at: Option<i64>,
    /// The verification papers present, metadata only.
    #[serde(default)]
    documents: Vec<ClaimDocument>,
    /// A paper or name changed since staff sent the row back for a fix.
    #[serde(default)]
    fix_changed: bool,
}

/// One claim's details row (section 9/D25): the whole object replaced per
/// write, versioned, with the writing sign-in recorded. The server seals it
/// (D26); the loopback mock keeps it in plaintext, which nothing reads.
#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
struct DetailsRow {
    version: u64,
    /// Unix seconds of the last write; null before the first.
    updated_at: Option<i64>,
    /// The details object exactly as stored after validation and trimming.
    /// Names are NOT here: they live on the claim row (D24).
    fields: serde_json::Map<String, Value>,
    /// The sign-in that wrote it.
    #[serde(default)]
    writer_session: String,
}

/// One stored BIR confirmation. The mock keeps the account and claim key because a live server joins
/// the feed to the TIN row at read time: pausing or removing that row hides the confirmation without
/// deleting its bytes.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct BirConfirmation {
    id: String,
    /// The account whose TIN row the confirmation belongs to.
    account: String,
    profile_id: String,
    root: String,
    branch: String,
    file_name: Option<String>,
    form_type: Option<String>,
    period: Option<String>,
    bir_received_at: Option<i64>,
    received_at: i64,
    /// Microseconds since the epoch: the cursor's exact ordering key.
    stored_at_micros: i64,
    ticket: Option<String>,
    /// The account email the ticket was issued to, when it has one. Another account's ticket is
    /// never shown; its presence is `sent_through_share`.
    ticket_account_email: Option<String>,
    raw: Vec<u8>,
}

/// The latest phone hand-off of one claim. The loopback mock keeps the token
/// so a test can act as the phone without any sign-in, while the app sees
/// exactly the per-profile API.
struct ClaimHandoff {
    state: String,
    expires_at: i64,
    received: Vec<String>,
    token: String,
    kinds: Vec<String>,
}
/// One email sign-in request: its secret's hash, its current code and link, and when they stop working.
struct EmailRequest {
    email: String,
    secret_hash: String,
    code: String,
    link: String,
    started: Instant,
    expires: Instant,
    resend_at: Instant,
    attempts_left: u32,
    spent: bool,
    install: Option<String>,
}
/// A registered device: one row per account and install.
struct DeviceRow {
    id: String,
    /// The sign-in that registered it.
    session: String,
    platform: String,
    name: String,
}
/// One PIN-reset request: bound to the sign-in whose bearer token asked for it. The PIN itself is never here.
struct PinResetRequest {
    session: String,
    email: String,
    code: String,
    device_name: String,
    expires: Instant,
    attempts_left: u32,
    spent: bool,
}

/// One Ask-to-file request. The owner is the account with the verified row;
/// `tax_profile_id` in the API is the asker's own row of the same TIN.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct AccessAsk {
    id: String,
    owner_account: String,
    asker_account: String,
    asker_profile_id: String,
    root: String,
    branch: String,
    state: String,
    asked_at: i64,
    answered_at: Option<i64>,
}

/// One live share of an owner's TIN with another account.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ShareGrant {
    id: String,
    owner_account: String,
    grantee_account: String,
    root: String,
    branch: String,
    role: String,
    since: i64,
    /// Since when the owner lets the other account read the TIN's mail.
    #[serde(default)]
    mail_since: Option<i64>,
}
#[derive(Default)]
struct State {
    options: MockOptions,
    devices: HashMap<String, Device>,
    users: HashMap<String, User>,
    sessions: HashMap<String, User>,
    grants: Vec<Grant>,
    email_requests: HashMap<String, EmailRequest>,
    pin_reset_requests: HashMap<String, PinResetRequest>,
    /// `(email, subject)` of each PIN-reset mail the mock "sent": the code mail and the notice.
    pin_reset_mails: Vec<(String, String)>,
    /// Codes handed out so far (the counter behind [`MockOptions::code`]).
    codes_issued: u32,
    /// When a code was mailed, per address (the per-address limit, and what a test counts).
    mailed: HashMap<String, Vec<Instant>>,
    /// Start and resend calls, and verify calls, per network (the per-network limits).
    network_starts: HashMap<IpAddr, Vec<Instant>>,
    network_verifies: HashMap<IpAddr, Vec<Instant>>,
    /// By (account, install id); a registration without an install id gets a row of its own.
    registered: HashMap<(String, String), DeviceRow>,
    /// The sign-ins (grant sessions) that have registered their device: one each.
    registered_sessions: std::collections::HashSet<String>,
    /// Every account's live TIN claims, oldest first.
    claims: Vec<Claim>,
    /// Details rows by claim id; absent means never written (version 0).
    details: HashMap<String, DetailsRow>,
    /// `PUT .../details` calls per sign-in, for the 60-an-hour limit.
    details_writes: HashMap<String, Vec<Instant>>,
    /// Every authenticated `PUT .../details` request, answered or refused.
    details_puts: usize,
    /// Test-scripted one-shot refusals: (row id, field, answer delay). A server
    /// stricter than this build is the rule-drift case the drain's bad-field
    /// path exists for; the aligned validators can no longer produce it, so the
    /// fixture scripts it.
    scripted_details_refusals: Vec<(String, String, u64)>,
    /// Counts every scripted refusal the moment its answer starts — before the
    /// delay — so a test can tell the write is in flight without waiting on
    /// the state lock the sleeping answer holds.
    scripted_refusal_starts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Synthetic sharing-invite rows a test puts on an account, by account id.
    invite_rows: HashMap<String, Vec<Value>>,
    /// Ask-to-file requests, oldest first.
    asks: Vec<AccessAsk>,
    /// Live shares, oldest first.
    shares: Vec<ShareGrant>,
    /// Countable id suffixes behind `ask-N` and `share-N`.
    ask_ids: usize,
    share_ids: usize,
    /// Ask-to-file calls per sign-in, for the hourly limit.
    ask_writes: HashMap<String, Vec<Instant>>,
    /// `(account, root, branch)` rows whose next ask the test control makes rate limited.
    limited_shares: std::collections::HashSet<(String, String, String)>,
    /// `GET` and `POST /api/tax-profiles` calls per sign-in (grant session), for their limits.
    profile_reads: HashMap<String, Vec<Instant>>,
    /// Synthetic `GET /api/tax-profiles` failures a test still owes.
    profile_read_failures: usize,
    /// The waiting copy's effective time, fixed when the 24 hours start and
    /// unchanged while the setting stays waiting (a new change restarts it).
    copy_effective_at: Option<i64>,
    /// Whether a copy address was in effect when the waiting change was made
    /// (the answer's `current_hint`): turning copy on waits with none, a
    /// change of address waits with the old one.
    copy_waiting_current: bool,
    profile_adds: HashMap<String, Vec<Instant>>,
    /// Every `POST /api/tax-profiles` request, answered or refused.
    profile_posts: usize,
    /// Document writes, send-for-review tries, hand-off creations and hand-off polls per sign-in.
    profile_writes: HashMap<String, Vec<Instant>>,
    review_posts: HashMap<String, Vec<Instant>>,
    handoff_posts: HashMap<String, Vec<Instant>>,
    handoff_reads: HashMap<String, Vec<Instant>>,
    /// The latest hand-off of each `(account, claim id)`: ids are deterministic
    /// in the loopback mock, so the account belongs in the key.
    handoffs: HashMap<(String, String), ClaimHandoff>,
    /// `POST /api/tickets` calls, answered or refused.
    ticket_posts: usize,
    /// `POST /api/v2/submissions` calls, answered or refused. The practice proof expects zero.
    submission_posts: usize,
    /// BIR confirmations the lab inserted, newest ordering decided at read time.
    confirmations: Vec<BirConfirmation>,
    /// Feed, item and raw reads per sign-in (grant session), for the protocol's shared limit.
    confirmation_reads: HashMap<String, Vec<Instant>>,
    /// The letters an account has read, as `(account, letter id)`.
    mail_read: std::collections::HashSet<(String, String)>,
    /// `/api/mail/*` calls per sign-in, for their limit.
    mail_calls: HashMap<String, Vec<Instant>>,
}

/// The slice of the state a restart keeps, as `state.json` in
/// [`MockOptions::state_dir`]: the accounts, their live sessions and grants,
/// the registered devices and the TIN claims — everything a later run needs
/// to sign in as the same user and to answer a session's stored tokens.
/// Expiries persist as the seconds still left, rebased onto the load's clock.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Snapshot {
    users: HashMap<String, User>,
    sessions: HashMap<String, User>,
    grants: Vec<GrantSnap>,
    devices: HashMap<String, DeviceSnap>,
    registered: Vec<RegisteredSnap>,
    registered_sessions: Vec<String>,
    claims: Vec<Claim>,
    #[serde(default)]
    details: HashMap<String, DetailsRow>,
    #[serde(default)]
    confirmations: Vec<BirConfirmation>,
    #[serde(default)]
    asks: Vec<AccessAsk>,
    #[serde(default)]
    shares: Vec<ShareGrant>,
    #[serde(default)]
    ask_ids: usize,
    #[serde(default)]
    share_ids: usize,
    #[serde(default)]
    limited_shares: std::collections::HashSet<(String, String, String)>,
    #[serde(default)]
    mail_read: std::collections::HashSet<(String, String)>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct GrantSnap {
    user: User,
    session: String,
    install: Option<String>,
    access: String,
    access_ttl_secs: u64,
    refresh: String,
    refresh_ttl_secs: u64,
    scope: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct DeviceSnap {
    install: Option<String>,
    code: String,
    ttl_secs: u64,
    decision: Option<Option<User>>,
    consumed: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RegisteredSnap {
    account: String,
    install: String,
    id: String,
    session: String,
    platform: String,
    name: String,
}

fn ttl(deadline: Instant, now: Instant) -> u64 {
    deadline.saturating_duration_since(now).as_secs()
}

fn snapshot(state: &State) -> Snapshot {
    let now = Instant::now();
    Snapshot {
        users: state.users.clone(),
        sessions: state.sessions.clone(),
        grants: state
            .grants
            .iter()
            .map(|grant| GrantSnap {
                user: grant.user.clone(),
                session: grant.session.clone(),
                install: grant.install.clone(),
                access: grant.access.clone(),
                access_ttl_secs: ttl(grant.access_expires, now),
                refresh: grant.refresh.clone(),
                refresh_ttl_secs: ttl(grant.refresh_expires, now),
                scope: grant.scope.clone(),
            })
            .collect(),
        devices: state
            .devices
            .iter()
            .map(|(key, device)| {
                (
                    key.clone(),
                    DeviceSnap {
                        install: device.install.clone(),
                        code: device.code.clone(),
                        ttl_secs: ttl(device.expires, now),
                        decision: device.decision.clone(),
                        consumed: device.consumed,
                    },
                )
            })
            .collect(),
        registered: state
            .registered
            .iter()
            .map(|((account, install), row)| RegisteredSnap {
                account: account.clone(),
                install: install.clone(),
                id: row.id.clone(),
                session: row.session.clone(),
                platform: row.platform.clone(),
                name: row.name.clone(),
            })
            .collect(),
        registered_sessions: state.registered_sessions.iter().cloned().collect(),
        claims: state.claims.clone(),
        details: state.details.clone(),
        confirmations: state.confirmations.clone(),
        asks: state.asks.clone(),
        shares: state.shares.clone(),
        ask_ids: state.ask_ids,
        share_ids: state.share_ids,
        limited_shares: state.limited_shares.clone(),
        mail_read: state.mail_read.clone(),
    }
}

fn restore(state: &mut State, snap: Snapshot) {
    let now = Instant::now();
    state.users = snap.users;
    state.sessions = snap.sessions;
    state.grants = snap
        .grants
        .into_iter()
        .map(|grant| Grant {
            user: grant.user,
            session: grant.session,
            install: grant.install,
            access: grant.access,
            access_expires: now + Duration::from_secs(grant.access_ttl_secs),
            refresh: grant.refresh,
            refresh_expires: now + Duration::from_secs(grant.refresh_ttl_secs),
            scope: grant.scope,
        })
        .collect();
    state.devices = snap
        .devices
        .into_iter()
        .map(|(key, device)| {
            (
                key,
                Device {
                    install: device.install,
                    code: device.code,
                    expires: now + Duration::from_secs(device.ttl_secs),
                    decision: device.decision,
                    consumed: device.consumed,
                },
            )
        })
        .collect();
    state.registered = snap
        .registered
        .into_iter()
        .map(|row| {
            (
                (row.account, row.install),
                DeviceRow {
                    id: row.id,
                    session: row.session,
                    platform: row.platform,
                    name: row.name,
                },
            )
        })
        .collect();
    state.registered_sessions = snap.registered_sessions.into_iter().collect();
    state.claims = snap.claims;
    state.details = snap.details;
    state.confirmations = snap.confirmations;
    state.asks = snap.asks;
    state.shares = snap.shares;
    state.ask_ids = snap.ask_ids;
    state.share_ids = snap.share_ids;
    state.limited_shares = snap.limited_shares;
    state.mail_read = snap.mail_read;
}

fn state_file(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("state.json")
}

/// Writes the state's persistent slice atomically; a crash mid-write cannot
/// tear the file a restart reads.
fn save_state(dir: &std::path::Path, state: &State) {
    let file = state_file(dir);
    let snap = snapshot(state);
    let Ok(bytes) = serde_json::to_vec(&snap) else {
        return;
    };
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, &bytes).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
}

/// The saved state in `dir`, if any and readable; a corrupt file is no state
/// at all rather than a refusal: the mock is a test rig, not a vault.
fn load_state(dir: &std::path::Path) -> Option<Snapshot> {
    let bytes = std::fs::read(state_file(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Put one claim on an account, replacing the same root and branch, whose id
/// it keeps: letters stand under it. The server's add route and a start-up
/// seed share exactly this write.
fn upsert_claim(
    state: &mut State,
    email: &str,
    tin: &str,
    name: &str,
    state_of_tin: TinState,
) -> String {
    let (root, branch) = parse_combined_tin(tin).expect("a TIN of 9, 12 or 14 digits");
    let account = user(state, &email.to_ascii_lowercase()).id;
    let same =
        |claim: &Claim| claim.account == account && claim.root == root && claim.branch == branch;
    let id = state
        .claims
        .iter()
        .find(|claim| same(claim))
        .map_or_else(token, |claim| claim.id.clone());
    state.claims.retain(|claim| !same(claim));
    let active = matches!(state_of_tin, TinState::Approved | TinState::Paused);
    state.claims.push(Claim {
        id: id.clone(),
        account,
        kind: "personal".into(),
        root,
        branch,
        registered_name: name.to_owned(),
        trade_name: String::new(),
        state: state_of_tin,
        activated_at: active.then(unix_now),
        documents: Vec::new(),
        fix_changed: false,
    });
    id
}

/// A running account server. Dropping it closes the listener.
pub struct MockAccount {
    addr: SocketAddr,
    state: Arc<Mutex<State>>,
    scripted_refusal_starts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl MockAccount {
    pub async fn start(addr: SocketAddr, auto_approve: bool) -> std::io::Result<Self> {
        Self::start_with(
            addr,
            MockOptions {
                auto_approve,
                ..MockOptions::default()
            },
        )
        .await
    }

    pub async fn start_with(addr: SocketAddr, options: MockOptions) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr).await?;
        let addr = listener.local_addr()?;
        let state_dir = options.state_dir.clone();
        let seeded_copy_waiting = matches!(options.copy, ConfirmationCopy::Waiting);
        let mut initial = State {
            options,
            copy_waiting_current: seeded_copy_waiting,
            ..State::default()
        };
        if let Some(dir) = &state_dir {
            if let Some(snap) = load_state(dir) {
                restore(&mut initial, snap);
                println!(
                    "[mock-account] state loaded from {}: {} accounts, {} grants",
                    state_file(dir).display(),
                    initial.users.len(),
                    initial.grants.len()
                );
            } else {
                std::fs::create_dir_all(dir).ok();
            }
        }
        let seeded = initial.options.seed_tins.clone();
        for (email, tin, name, state_of_tin) in seeded {
            upsert_claim(&mut initial, &email, &tin, &name, state_of_tin);
        }
        let shares = initial.options.seed_shares.clone();
        for (owner, root, branch, role, grantee) in shares {
            seed_share(&mut initial, &owner, &root, &branch, &role, &grantee);
        }
        for (owner, root, branch, grantee) in initial.options.lend_mail.clone() {
            let now = unix_now();
            mail::seed_lent(&mut initial, &owner, &root, &branch, &grantee, now);
        }
        if let Some(email) = initial.options.mail_demo.clone() {
            mail::seed_demo(&mut initial, &email);
        }
        if let Some(dir) = &state_dir {
            save_state(dir, &initial);
        }
        let scripted_refusal_starts = initial.scripted_refusal_starts.clone();
        let state = Arc::new(Mutex::new(initial));
        let shared = state.clone();
        let task = tokio::spawn(async move {
            while let Ok((mut stream, peer)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move {
                    let work = async {
                        let response = match read_request(&mut stream).await {
                            Ok(mut request) => {
                                request.peer = peer.ip();
                                println!(
                                    "[mock-account] {} {}",
                                    request.method,
                                    request.target.split('?').next().unwrap_or("/")
                                );
                                {
                                    let mut locked =
                                        state.lock().unwrap_or_else(|e| e.into_inner());
                                    let response = dispatch(&request, &mut locked);
                                    if let Some(dir) = &locked.options.state_dir {
                                        save_state(dir, &locked);
                                    }
                                    response
                                }
                            }
                            Err(error) => oauth(400, "invalid_request", &error),
                        };
                        stream.write_all(&response.wire()).await?;
                        stream.shutdown().await
                    };
                    let _ = tokio::time::timeout(Duration::from_secs(20), work).await;
                });
            }
        });
        Ok(Self {
            addr,
            state,
            scripted_refusal_starts,
            task,
        })
    }
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }
    /// Set the TIN_MAIL option (`off`, `test`, `staff`, `on`) as the `/mock-settings`
    /// endpoint does; tests of the readers use it directly.
    pub fn set_tin_mail(&self, tin_mail: TinMail) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.options.tin_mail = tin_mail;
    }

    /// The code of the newest live email request for `email` (what the mail would say).
    pub fn code_for(&self, email: &str) -> Option<String> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        newest_request(&state, email).map(|(_, request)| request.code.clone())
    }
    /// The `(email, subject)` PIN-reset mails the mock recorded, oldest first.
    pub fn pin_reset_mails(&self) -> Vec<(String, String)> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pin_reset_mails
            .clone()
    }
    /// The newest live PIN-reset code for `email` (what the mock mailbox would hold).
    pub fn pin_reset_code_for(&self, email: &str) -> Option<String> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state
            .pin_reset_requests
            .values()
            .find(|request| request.email == email && !request.spent)
            .map(|request| request.code.clone())
    }
    /// How many codes were mailed to `email` (starts and resends), as the mock prints them.
    pub fn codes_mailed(&self, email: &str) -> usize {
        let state = self.state.lock().unwrap();
        state
            .mailed
            .get(&email.to_ascii_lowercase())
            .map_or(0, Vec::len)
    }
    /// The link token of the newest live email request for `email`.
    pub fn link_for(&self, email: &str) -> Option<String> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        newest_request(&state, email).map(|(_, request)| request.link.clone())
    }
    /// How many devices are registered (one row per account and install).
    pub fn registered_devices(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .registered
            .len()
    }
    /// The id, platform and name a device registered with, by install id.
    pub fn registered(&self, install_id: &str) -> Option<(String, String, String)> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .registered
            .iter()
            .find(|((_, install), _)| install == install_id)
            .map(|(_, row)| (row.id.clone(), row.platform.clone(), row.name.clone()))
    }
    /// A new sign-in of `email` (its account made on first use), as the BIR app's sign-in gets it: its access token.
    pub fn app_token(&self, email: &str) -> String {
        self.token_with_scope(email, SCOPE_APP)
    }
    /// A new sign-in of `email` with `scope` (another app's token, such as Books): its access token.
    pub fn token_with_scope(&self, email: &str, scope: &str) -> String {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let u = user(&mut state, &email.to_ascii_lowercase());
        let response = issue(&mut state, u, None, None);
        if let Some(grant) = state.grants.last_mut() {
            grant.scope = scope.to_owned();
        }
        let tokens: Value = serde_json::from_str(&response.body).unwrap_or_default();
        tokens["access_token"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
    /// Put `tin` (9, 12 or 14 digits, dashes allowed) on `email`'s account in `state`, as staff or the site would; a
    /// test TIN root too. Its claim id. Panics on a TIN of another shape: a test's mistake.
    pub fn add_tin(&self, email: &str, tin: &str, state_of_tin: TinState) -> String {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        upsert_claim(&mut state, email, tin, "SYNTHETIC TAXPAYER", state_of_tin)
    }
    /// Make the next `count` tax-profile list reads fail as a busy server.
    pub fn fail_tax_profile_reads(&self, count: usize) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .profile_read_failures = count;
    }
    /// Put a live TIN share on the mock: `role` is `file` or `view`, owner and
    /// grantee by email, the TIN by root and branch. A test fixture for what
    /// Ask to file answers with; the mock does not run the ask itself.
    pub fn add_share(&self, owner: &str, root: &str, branch: &str, role: &str, grantee: &str) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        seed_share(&mut state, owner, root, branch, role, grantee);
    }

    /// Put one raw sharing-invite row on `email`'s account, including a malformed one a parser test needs.
    pub fn add_invite_row(&self, email: &str, row: Value) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let account = user(&mut state, &email.to_ascii_lowercase()).id;
        state.invite_rows.entry(account).or_default().push(row);
    }
    /// How many authenticated `PUT .../details` requests came in, answered or refused.
    pub fn details_puts(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .details_puts
    }
    /// Seed one row's details as another device wrote them, by TIN in any
    /// dashed shape: the test knows the TIN, never the row id. The stored
    /// version after the write.
    pub fn seed_details(&self, tin: &str, fields: &[(&str, &str)]) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let wanted: String = tin.chars().filter(|c| c.is_ascii_digit()).collect();
        let index = state
            .claims
            .iter()
            .position(|claim| format!("{}{}", claim.root, claim.branch) == wanted)
            .expect("no claim for the seeded tin");
        let row_id = state.claims[index].id.clone();
        let mut stored = state.details.get(&row_id).cloned().unwrap_or_default();
        for (key, value) in fields {
            stored.fields.insert((*key).to_owned(), Value::from(*value));
        }
        stored.version += 1;
        stored.updated_at = Some(unix_now());
        let version = stored.version;
        state.details.insert(row_id, stored);
        version
    }
    /// The details fields the server row holds, as the test's evidence of
    /// what the writes carried.
    pub fn read_details(&self, tin: &str) -> Value {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let wanted: String = tin.chars().filter(|c| c.is_ascii_digit()).collect();
        let index = state
            .claims
            .iter()
            .position(|claim| format!("{}{}", claim.root, claim.branch) == wanted)
            .expect("no claim for the read tin");
        let row_id = state.claims[index].id.clone();
        let stored = state.details.get(&row_id).cloned().unwrap_or_default();
        Value::Object(
            stored
                .fields
                .into_iter()
                .collect::<serde_json::Map<String, Value>>(),
        )
    }

    /// Script the next `PUT .../details` for the TIN's row to be refused as
    /// `bad_field` on `field` after `delay_ms` — once, then the fixture is
    /// spent. The delay holds the answer open so a test can queue a newer edit
    /// while the write is in flight. A stricter tomorrow's server is the only
    /// honest bad-field source left once client and mock validation agree.
    pub fn refuse_next_details_put(&self, tin: &str, field: &str, delay_ms: u64) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let wanted: String = tin.chars().filter(|c| c.is_ascii_digit()).collect();
        let index = state
            .claims
            .iter()
            .position(|claim| format!("{}{}", claim.root, claim.branch) == wanted)
            .expect("no claim for the scripted refusal's tin");
        let row_id = state.claims[index].id.clone();
        state
            .scripted_details_refusals
            .push((row_id, field.to_owned(), delay_ms));
    }

    /// How many scripted refusals have started answering. Lock-free on
    /// purpose: the delayed answer holds the state lock, and a test syncing
    /// on the flight cannot wait for it.
    pub fn scripted_refusals_started(&self) -> usize {
        self.scripted_refusal_starts
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// How many `POST /api/tax-profiles` requests came in, refused or not.
    pub fn tax_profile_posts(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .profile_posts
    }
    /// How many ticket requests came in, including the practice account's refused one.
    pub fn ticket_posts(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ticket_posts
    }
    /// How many sealed submissions came in. A correct practice-account refusal keeps this at zero.
    pub fn submission_posts(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .submission_posts
    }
    /// The kind, TIN (`123-456-789-00000`), registered name and state of each claim on `email`'s account, oldest first.
    pub fn tins_of(&self, email: &str) -> Vec<(String, String, String, TinState)> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(account) = state.users.get(&email.to_ascii_lowercase()) else {
            return Vec::new();
        };
        state
            .claims
            .iter()
            .filter(|claim| claim.account == account.id)
            .map(|claim| {
                (
                    claim.kind.clone(),
                    dashed_tin(&claim.root, &claim.branch),
                    claim.registered_name.clone(),
                    claim.state.clone(),
                )
            })
            .collect()
    }
}
impl Drop for MockAccount {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn newest_request<'a>(state: &'a State, email: &str) -> Option<(&'a String, &'a EmailRequest)> {
    state
        .email_requests
        .iter()
        .filter(|(_, request)| request.email == email && !request.spent)
        .max_by_key(|(_, request)| request.expires)
}

struct Request {
    /// The caller's address: its network, for the per-network limits.
    peer: IpAddr,
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}
async fn read_request(stream: &mut TcpStream) -> Result<Request, String> {
    let mut bytes = Vec::new();
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if bytes.len() > 16 * 1024 {
            return Err("request headers too large".into());
        }
        let mut buf = [0; 1024];
        let n = stream.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("incomplete request".into());
        }
        bytes.extend_from_slice(&buf[..n]);
    };
    if end > 16 * 1024 {
        return Err("request headers too large".into());
    }
    let head = std::str::from_utf8(&bytes[..end]).map_err(|_| "invalid headers")?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split_whitespace();
    let method = first.next().unwrap_or_default().to_owned();
    let target = first.next().unwrap_or_default().to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    if headers.contains_key("transfer-encoding") {
        return Err("use content-length, not transfer-encoding".into());
    }
    let len = headers
        .get("content-length")
        .map(|s| s.parse::<usize>())
        .transpose()
        .map_err(|_| "invalid content-length")?
        .unwrap_or(0);
    if len > 11 * 1024 * 1024 {
        return Err("request body too large".into());
    }
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < len {
        let mut buf = vec![0; len - body.len()];
        let n = stream.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("incomplete body".into());
        }
        body.extend_from_slice(&buf[..n]);
    }
    body.truncate(len);
    if body.is_empty()
        && let Some(encoded) = headers.get("x-buwiz-request-body")
    {
        body = decode_b64(encoded).ok_or("invalid base64 body header")?;
    }
    Ok(Request {
        peer: IpAddr::from([127, 0, 0, 1]),
        method,
        target,
        headers,
        body,
    })
}

fn decode_b64(text: &str) -> Option<Vec<u8>> {
    data_encoding::BASE64.decode(text.as_bytes()).ok()
}

struct Response {
    status: u16,
    kind: &'static str,
    body: String,
    /// Exact bytes when the answer is not text (the raw confirmation mail). `body` is empty then.
    body_bytes: Option<Vec<u8>>,
    headers: Vec<(&'static str, String)>,
}
impl Response {
    fn wire(&self) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            204 => "No Content",
            303 => "See Other",
            400 => "Bad Request",
            401 => "Unauthorized",
            201 => "Created",
            403 => "Forbidden",
            404 => "Not Found",
            409 => "Conflict",
            429 => "Too Many Requests",
            _ => "Error",
        };
        let extra: String = self
            .headers
            .iter()
            .map(|(k, v)| format!("{k}: {v}\r\n"))
            .collect();
        let body = self.body_bytes.as_deref().unwrap_or(self.body.as_bytes());
        let head = format!(
            "HTTP/1.1 {} {reason}\r\ncontent-type: {}\r\ncontent-length: {}\r\ncache-control: no-store\r\nconnection: close\r\n{extra}\r\n",
            self.status,
            self.kind,
            body.len(),
        );
        let mut wire = head.into_bytes();
        wire.extend_from_slice(body);
        wire
    }
}
fn json_response(status: u16, body: Value) -> Response {
    Response {
        status,
        kind: "application/json",
        body: body.to_string(),
        body_bytes: None,
        headers: vec![],
    }
}
fn bytes_response(status: u16, kind: &'static str, bytes: Vec<u8>) -> Response {
    Response {
        status,
        kind,
        body: String::new(),
        body_bytes: Some(bytes),
        headers: vec![],
    }
}

fn oauth(status: u16, error: &str, description: &str) -> Response {
    json_response(
        status,
        json!({"error":error,"error_description":description}),
    )
}
fn html(body: String) -> Response {
    Response {
        status: 200,
        kind: "text/html; charset=utf-8",
        body: format!(
            "<!doctype html><html><head><meta name=viewport content='width=device-width,initial-scale=1'><title>Buwiz mock account</title><style>body{{font:18px system-ui;max-width:520px;margin:60px auto;padding:24px;background:#f5f7fa;color:#182433}}main{{padding:28px;background:white;border-radius:16px}}input,button{{font:inherit;padding:12px;margin:8px 0;max-width:100%;box-sizing:border-box}}button{{cursor:pointer}}label,input{{display:block}}small{{color:#596579}}</style></head><body><main><small>BUWIZ · LOCAL DEVELOPMENT ONLY</small>{body}</main></body></html>"
        ),
        body_bytes: None,
        headers: vec![],
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn form(text: &str) -> HashMap<String, String> {
    text.split('&')
        .filter_map(|s| s.split_once('='))
        .filter_map(|(k, v)| {
            Some((
                urlencoding::decode(&k.replace('+', " ")).ok()?.into_owned(),
                urlencoding::decode(&v.replace('+', " ")).ok()?.into_owned(),
            ))
        })
        .collect()
}
fn safe_next(s: &str) -> &str {
    let local = |path: &str| {
        path.starts_with('/')
            && !path.starts_with("//")
            && !path.chars().any(|c| c.is_control() || c == '\\')
    };
    if local(s) && urlencoding::decode(s).is_ok_and(|decoded| local(&decoded)) {
        s
    } else {
        "/device"
    }
}
fn redirect(next: &str) -> Response {
    Response {
        status: 303,
        kind: "text/plain",
        body: "Continue".into(),
        body_bytes: None,
        headers: vec![("location", next.to_owned())],
    }
}
fn token() -> String {
    Uuid::new_v4().to_string()
}
/// The deterministic id a practice account gets in the loopback mock. Rooms are keyed by user id; the e2e runner
/// must know the invented review account's id before sign-in so it can plant that account's scratch room. This is
/// mock-only test support: production user ids stay the server's own.
pub fn practice_user_id(email: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(email.to_ascii_lowercase().as_bytes());
    format!("practice-user-{}", hex::encode(digest)[..16].to_owned())
}

fn user(state: &mut State, email: &str) -> User {
    if let Some(held) = state.users.get(email) {
        return held.clone();
    }
    let id = if is_practice(state, email) {
        practice_user_id(email)
    } else {
        token()
    };
    let made = User {
        id,
        email: email.to_owned(),
    };
    state.users.insert(email.to_owned(), made.clone());
    // Test TINs are added by Buwiz, never from the app: a new account carries both test roots already active,
    // as production accounts do. Real roots are untouched.
    for root in TEST_ROOTS {
        state.claims.push(Claim {
            id: token(),
            account: made.id.clone(),
            kind: "personal".into(),
            root: root.into(),
            branch: "00000".into(),
            registered_name: "TEST TIN".into(),
            trade_name: String::new(),
            state: TinState::Approved,
            activated_at: Some(unix_now()),
            documents: Vec::new(),
            fix_changed: false,
        });
    }
    if is_practice(state, email) {
        mail::put_practice_letters(state, &made.id);
    }
    made
}
fn issue(
    state: &mut State,
    user: User,
    session: Option<String>,
    install: Option<String>,
) -> Response {
    let access = token();
    let refresh = token();
    state.grants.push(Grant {
        user,
        session: session.unwrap_or_else(token),
        install,
        access: access.clone(),
        access_expires: Instant::now() + TTL,
        refresh: refresh.clone(),
        refresh_expires: Instant::now() + Duration::from_secs(90 * 86400),
        scope: SCOPE_APP.to_owned(),
    });
    json_response(
        200,
        json!({"access_token":access,"refresh_token":refresh,"token_type":"Bearer","expires_in":900,"scope":"app"}),
    )
}

fn dispatch(r: &Request, state: &mut State) -> Response {
    let auto = state.options.auto_approve;
    let (path, query) = r.target.split_once('?').unwrap_or((&r.target, ""));
    if path.starts_with("/handoff/") {
        return phone_handoff_endpoint(r, state, path);
    }
    let query = form(query);
    let body = String::from_utf8_lossy(&r.body);
    let fields = form(&body);
    let value: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    let field = |k: &str| fields.get(k).map(String::as_str).unwrap_or_default();
    let session = r
        .headers
        .get("cookie")
        .and_then(|c| {
            c.split(';')
                .find_map(|s| s.trim().strip_prefix("mock_session="))
        })
        .and_then(|s| state.sessions.get(s))
        .cloned();
    if r.method == "GET"
        && let Some(id) = path
            .strip_prefix("/api/tax-profiles/")
            .and_then(|rest| rest.strip_suffix("/details"))
    {
        return tax_profile_details_get(r, state, id);
    }
    if r.method == "GET"
        && let Some(rest) = path.strip_prefix("/api/bir-confirmations/")
    {
        if let Some(id) = rest.strip_suffix("/raw") {
            return bir_confirmation_raw(r, state, id);
        }
        if !rest.contains('/') {
            return bir_confirmation(r, state, rest);
        }
    }
    if r.method == "POST"
        && let Some(id) = path
            .strip_prefix("/api/access-requests/")
            .and_then(|rest| rest.strip_suffix("/answer"))
    {
        return answer_access_request(r, state, id);
    }
    match (r.method.as_str(), path) {
        ("POST", "/auth/device/start") => {
            if get("client_id") != "buwiz-desktop" {
                return oauth(401, "invalid_client", "unknown client_id");
            }
            let install = value
                .get("install_id")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if install.as_deref().is_some_and(|id| !valid_install_id(id)) {
                return oauth(400, "bad_install_id", "malformed install_id");
            }
            let device = token();
            let code = token()[..8].to_ascii_uppercase();
            let code = format!("{}-{}", &code[..4], &code[4..]);
            let decision = if auto {
                Some(Some(user(state, DEFAULT_EMAIL)))
            } else {
                None
            };
            state.devices.insert(
                device.clone(),
                Device {
                    install,
                    code: code.clone(),
                    expires: Instant::now() + TTL,
                    decision,
                    consumed: false,
                },
            );
            println!("[mock-account] user code: {code}");
            let host = r
                .headers
                .get("host")
                .map(String::as_str)
                .unwrap_or("localhost:3008");
            let uri = format!("http://{host}/device");
            json_response(
                200,
                json!({"device_code":device,"user_code":code,"verification_uri":uri,"verification_uri_complete":format!("{uri}?user_code={code}"),"expires_in":900,"interval":5}),
            )
        }
        ("POST", "/auth/device/poll") => {
            if get("client_id") != "buwiz-desktop" {
                return oauth(401, "invalid_client", "unknown client_id");
            }
            let Some(d) = state.devices.get_mut(get("device_code")) else {
                return oauth(400, "invalid_grant", "unknown device code");
            };
            if d.consumed {
                return oauth(400, "invalid_grant", "device code already used");
            }
            if d.expires <= Instant::now() {
                return oauth(400, "expired_token", "sign-in request expired");
            }
            match d.decision.clone() {
                None => oauth(400, "authorization_pending", "waiting for approval"),
                Some(None) => oauth(400, "access_denied", "sign-in declined"),
                Some(Some(user)) => {
                    d.consumed = true;
                    let install = d.install.clone();
                    issue(state, user, None, install)
                }
            }
        }
        ("GET", "/me") | ("POST", "/api/auth/logout") => {
            let bearer = r
                .headers
                .get("authorization")
                .and_then(|s| s.strip_prefix("Bearer "))
                .unwrap_or_default();
            let Some(i) = state
                .grants
                .iter()
                .position(|g| g.access == bearer && g.access_expires > Instant::now())
            else {
                return oauth(401, "invalid_token", "invalid access token");
            };
            if path == "/me" {
                let u = &state.grants[i].user;
                let practice = is_practice(state, &u.email);
                let body = if state.options.omit_practice {
                    json!({"user_id":u.id,"email":u.email})
                } else {
                    json!({"user_id":u.id,"email":u.email,"practice":practice})
                };
                json_response(200, body)
            } else {
                state.grants.remove(i);
                json_response(200, json!({}))
            }
        }
        ("POST", "/oauth/token") => {
            if field("client_id") != "buwiz-desktop" {
                return oauth(401, "invalid_client", "unknown client_id");
            }
            if field("grant_type") != "refresh_token" {
                return oauth(400, "unsupported_grant_type", "use refresh_token");
            }
            let Some(i) = state.grants.iter().position(|g| {
                g.refresh == field("refresh_token") && g.refresh_expires > Instant::now()
            }) else {
                return oauth(400, "invalid_grant", "invalid refresh token");
            };
            let old = state.grants.remove(i);
            let scope = old.scope.clone();
            let response = issue(state, old.user, Some(old.session), old.install);
            if let Some(grant) = state.grants.last_mut() {
                grant.scope = scope;
            }
            response
        }
        ("GET", "/login" | "/signup") => {
            let next = safe_next(query.get("next").map(String::as_str).unwrap_or("/device"));
            html(format!(
                "<h1>{}</h1><p>Use a development email. No password or email code is required.</p><form method=post action=/login><label>Email<input type=email name=email value='{DEFAULT_EMAIL}' required></label><input type=hidden name=next value='{}'><button>Continue</button></form>",
                if path == "/signup" {
                    "Create account"
                } else {
                    "Sign in"
                },
                escape(next)
            ))
        }
        ("POST", "/login" | "/signup") => {
            let email = field("email").trim();
            if email.is_empty() || !email.contains('@') || email.len() > 254 {
                return oauth(400, "invalid_request", "enter a development email");
            }
            let u = user(state, email);
            let id = token();
            state.sessions.insert(id.clone(), u);
            let mut response = redirect(safe_next(field("next")));
            response.headers.push((
                "set-cookie",
                format!("mock_session={id}; Path=/; HttpOnly; SameSite=Lax"),
            ));
            response
        }
        ("GET", "/device") => {
            let code = query
                .get("user_code")
                .map(String::as_str)
                .unwrap_or_default();
            if session.is_none() {
                return redirect(&format!("/login?next={}", urlencoding::encode(&r.target)));
            }
            if !state
                .devices
                .values()
                .any(|d| d.code == code && d.expires > Instant::now() && !d.consumed)
            {
                return html(
                    "<h1>Unknown or expired device code</h1><p>Start sign-in again in the app.</p>"
                        .into(),
                );
            }
            html(format!(
                "<h1>Approve this device?</h1><p>Signed in as <strong>{}</strong></p><h2>{}</h2><form method=post action=/device/decision><input type=hidden name=user_code value='{}'><button name=decision value=approve>Approve</button> <button name=decision value=deny>Deny</button></form>",
                escape(&session.unwrap().email),
                escape(code),
                escape(code)
            ))
        }
        ("POST", "/device/decision") => {
            let Some(u) = session else {
                return oauth(401, "invalid_request", "sign in first");
            };
            if !matches!(field("decision"), "approve" | "deny") {
                return oauth(400, "invalid_request", "choose approve or deny");
            }
            let Some(d) = state.devices.values_mut().find(|d| {
                d.code == field("user_code") && !d.consumed && d.expires > Instant::now()
            }) else {
                return oauth(400, "expired_token", "unknown or expired device code");
            };
            d.decision = Some(if field("decision") == "approve" {
                Some(u)
            } else {
                None
            });
            html(format!(
                "<h1>Device {}</h1><p>You can return to the Buwiz app.</p>",
                if field("decision") == "approve" {
                    "approved"
                } else {
                    "denied"
                }
            ))
        }
        ("POST", "/auth/email/start" | "/auth/email/resend" | "/auth/email/verify")
            if state.options.no_email =>
        {
            oauth(404, "not_found", "no such endpoint")
        }
        ("POST", "/auth/email/start" | "/auth/email/resend" | "/auth/email/verify")
            if state.options.html || state.options.html_429 =>
        {
            let mut page = html("<h1>Just a moment...</h1><p>Checking your browser.</p>".into());
            if state.options.html_429 {
                page.status = 429;
            }
            page
        }
        ("POST", "/auth/email/start" | "/auth/email/resend") => {
            let limit = state.options.start_per_network;
            if let Some(refused) = per_network(&mut state.network_starts, r.peer, limit) {
                return refused;
            }
            if path == "/auth/email/start" {
                email_start(state, &value)
            } else {
                email_resend(state, &value)
            }
        }
        ("POST", "/auth/email/verify") if state.options.busy_verify => {
            let mut busy = failure(
                503,
                "busy",
                "The server is busy. Try again in a moment.",
                json!({}),
            );
            busy.headers.push(("retry-after", "5".into()));
            busy
        }
        ("POST", "/auth/email/verify") => {
            let limit = state.options.verify_per_network;
            if let Some(refused) = per_network(&mut state.network_verifies, r.peer, limit) {
                return refused;
            }
            email_verify(state, &value)
        }
        ("GET", "/.well-known/buwiz-trust.json") => Response {
            status: 200,
            kind: "application/jose",
            body: MOCK_TRUST_JWS.into(),
            body_bytes: None,
            headers: vec![],
        },
        ("GET", "/.well-known/buwiz-hpke.json") => json_response(
            200,
            serde_json::from_str(MOCK_HPKE_JSON).unwrap_or_else(|_| json!({"keys": []})),
        ),
        ("POST", "/api/tickets") => ticket(r, state),
        ("POST", "/api/v2/submissions") => {
            state.submission_posts += 1;
            failure(
                400,
                "invalid_request",
                "The mock relay accepts no submission in this proof.",
                json!({}),
            )
        }
        ("POST", "/api/pin-reset/start") => pin_reset_start(r, state, &value),
        ("POST", "/api/pin-reset/verify") => pin_reset_verify(r, state, &value),
        ("POST", "/api/devices") => register_device(r, state, &value),
        ("GET", "/api/bir-confirmations") => bir_confirmations(r, state, &query),
        ("GET", "/api/mail/boxes") => mail::boxes(r, state),
        ("POST", "/api/mail/read") => mail::mark_read(r, state, &value),
        ("POST", "/lab/bir-confirmations") => lab_insert_confirmation(r, state, &value),
        // Mock-only test support (loopback): flip `TIN_MAIL` and the copy seed
        // mid-run. Production reads its settings where they are used; the mock
        // needs a runner's hand.
        ("POST", "/mock-settings") => {
            let mut answer = json!({});
            let mut changed = false;
            if let Some(raw) = value.get("tin_mail").and_then(Value::as_str) {
                let parsed = match raw {
                    "off" => Some(TinMail::Off),
                    "test" => Some(TinMail::Test),
                    "staff" => Some(TinMail::Staff),
                    "on" => Some(TinMail::On),
                    _ => None,
                };
                let Some(tin_mail) = parsed else {
                    return api_error(400, "invalid_request", "tin_mail is off, test, staff or on");
                };
                state.options.tin_mail = tin_mail;
                println!("[mock-account] TIN_MAIL now {raw}");
                answer["tin_mail"] = json!(raw);
                changed = true;
            }
            if let Some(raw) = value.get("copy").and_then(Value::as_str) {
                let parsed = match raw {
                    "off" => Some(ConfirmationCopy::Off),
                    "on" => Some(ConfirmationCopy::On),
                    "waiting" => Some(ConfirmationCopy::Waiting),
                    _ => None,
                };
                let Some(copy) = parsed else {
                    return api_error(400, "invalid_request", "copy is off, on or waiting");
                };
                state.copy_waiting_current = matches!(state.options.copy, ConfirmationCopy::On);
                state.options.copy = copy;
                state.copy_effective_at = None;
                println!("[mock-account] copy now {raw}");
                answer["copy"] = json!(raw);
                changed = true;
            }
            if changed {
                json_response(200, answer)
            } else {
                api_error(
                    400,
                    "invalid_request",
                    "tin_mail is off, test, staff or on; copy is off, on or waiting",
                )
            }
        }
        ("GET", "/api/tax-profiles") => tax_profiles(r, state, &query),
        ("POST", "/api/tax-profiles") => add_tax_profile(r, state),
        ("GET", "/api/invites") => my_invites(r, state),
        ("GET", "/api/access-requests") => my_access_requests(r, state),
        ("POST", "/api/test/sharing") => test_sharing(r, state),
        _ => tax_profile_endpoint(r, state, path, &query),
    }
}

fn nested_failure(status: u16, code: &str, message: &str) -> Response {
    json_response(status, json!({"error":{"code":code,"message":message}}))
}

fn pin_reset_bearer<'a>(r: &Request, state: &'a State) -> Result<(usize, &'a Grant), Response> {
    let bearer = r
        .headers
        .get("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    match state
        .grants
        .iter()
        .enumerate()
        .find(|(_, g)| g.access == bearer && g.access_expires > Instant::now())
    {
        Some(found) => Ok(found),
        None => Err(nested_failure(
            401,
            "invalid_token",
            "The sign-in token is not valid.",
        )),
    }
}

/// `POST /api/pin-reset/start`: the mock mails the deterministic next code and records the mail.
fn pin_reset_start(r: &Request, state: &mut State, value: &Value) -> Response {
    let (_, grant) = match pin_reset_bearer(r, state) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let session = grant.session.clone();
    let email = grant.user.email.clone();
    let account = grant.user.id.clone();
    let install = grant.install.clone();
    let request_id = token();
    let code = new_code(state);
    let device_name = value
        .get("device_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            install.as_deref().and_then(|install| {
                state
                    .registered
                    .get(&(account.clone(), install.to_owned()))
                    .map(|row| row.name.clone())
            })
        })
        .unwrap_or_else(|| "this device".into());
    state
        .pin_reset_mails
        .push((email.clone(), "Your eBIRForms PIN reset code".into()));
    println!("[mock-account] PIN reset mail for {email}: Your eBIRForms PIN reset code");
    println!("[mock-account] PIN reset code for {email}: {code}");
    state.pin_reset_requests.insert(
        request_id.clone(),
        PinResetRequest {
            session,
            email,
            code,
            device_name,
            expires: Instant::now() + Duration::from_secs(600),
            attempts_left: ATTEMPTS,
            spent: false,
        },
    );
    json_response(200, json!({"request_id":request_id,"expires_in":600}))
}

/// `POST /api/pin-reset/verify`: the notice is recorded before the success answer, as the server contract orders it.
fn pin_reset_verify(r: &Request, state: &mut State, value: &Value) -> Response {
    let (_, grant) = match pin_reset_bearer(r, state) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let session = grant.session.clone();
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    let Some(request) = state.pin_reset_requests.get_mut(get("request_id")) else {
        return nested_failure(400, "code_invalid", "That reset code is not right.");
    };
    if request.spent || request.session != session {
        return nested_failure(400, "code_invalid", "That reset code is not right.");
    }
    if request.expires <= Instant::now() {
        return nested_failure(400, "code_expired", "That reset code has expired.");
    }
    if request.attempts_left == 0 {
        return nested_failure(
            400,
            "too_many_tries",
            "Too many wrong codes. Ask for a new reset code.",
        );
    }
    if get("code") != request.code {
        request.attempts_left -= 1;
        return if request.attempts_left == 0 {
            nested_failure(
                400,
                "too_many_tries",
                "Too many wrong codes. Ask for a new reset code.",
            )
        } else {
            nested_failure(400, "code_invalid", "That reset code is not right.")
        };
    }
    request.spent = true;
    let email = request.email.clone();
    let device = request.device_name.clone();
    println!("[mock-account] PIN reset mail for {email}: A PIN reset was asked for in eBIRForms");
    state
        .pin_reset_mails
        .push((email, "A PIN reset was asked for in eBIRForms".into()));
    json_response(
        200,
        json!({"verified":true,"device":device,"at":unix_now()}),
    )
}

/// The contract's error: `{"error": code, "message": sentence}` and whatever else the code carries; a `retry_after` is
/// also the `Retry-After` header.
fn failure(status: u16, code: &str, message: &str, extra: Value) -> Response {
    let mut body = json!({"error": code, "message": message});
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            body.insert(key.clone(), value.clone());
        }
    }
    let retry = body.get("retry_after").and_then(Value::as_u64);
    let mut response = json_response(status, body);
    if let Some(seconds) = retry {
        response.headers.push(("retry-after", seconds.to_string()));
    }
    response
}

/// The per-address limit: `too_many_requests` once an hour holds [`PER_ADDRESS_HOURLY`] codes for the address. As the
/// server's, its `retry_after` is a fixed hour, not the time until the oldest code is an hour old.
fn over_the_limit(state: &mut State, email: &str) -> Option<Response> {
    let hour = Duration::from_secs(3600);
    let mailed = state.mailed.entry(email.to_owned()).or_default();
    mailed.retain(|at| at.elapsed() < hour);
    if mailed.len() < PER_ADDRESS_HOURLY {
        return None;
    }
    Some(failure(
        429,
        "too_many_requests",
        "Too many sign-in codes were sent to this address. Try again later.",
        json!({"retry_after": hour.as_secs()}),
    ))
}

/// A per-network limit: `limit` calls an hour from `peer`, every call counted, answered or not; the next is
/// `too_many_requests` with an hour's wait (as the per-address limit's), and is not counted.
fn per_network(
    calls: &mut HashMap<IpAddr, Vec<Instant>>,
    peer: IpAddr,
    limit: usize,
) -> Option<Response> {
    let hour = Duration::from_secs(3600);
    let made = calls.entry(peer).or_default();
    made.retain(|at| at.elapsed() < hour);
    if made.len() >= limit {
        return Some(failure(
            429,
            "too_many_requests",
            "Too many requests from this network. Try again later.",
            json!({"retry_after": hour.as_secs()}),
        ));
    }
    made.push(Instant::now());
    None
}

/// A code went out to `email` (counted for the limit and for tests).
fn mailed(state: &mut State, email: &str) {
    state
        .mailed
        .entry(email.to_owned())
        .or_default()
        .push(Instant::now());
}

fn secret_hash(secret: &str) -> String {
    data_encoding::BASE64URL_NOPAD.encode(&Sha256::digest(secret.as_bytes()))
}

fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.len() <= 254
        && !email.chars().any(char::is_whitespace)
        && !domain.contains('@')
}

fn valid_install_id(id: &str) -> bool {
    (16..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn seconds_until(when: Instant) -> u64 {
    when.saturating_duration_since(Instant::now())
        .as_secs_f64()
        .ceil() as u64
}

/// The next code: the first one counted up by the codes handed out so far (or random), so each differs from the last.
fn new_code(state: &mut State) -> String {
    let issued = state.codes_issued;
    state.codes_issued += 1;
    let n = match state.options.code.as_deref().map(str::parse::<u32>) {
        Some(Ok(first)) => first.wrapping_add(issued),
        _ => u32::from_le_bytes(rand::random::<[u8; 4]>()),
    } % 1_000_000;
    format!("{n:06}")
}

/// A request's code and link start over: a new pair (the old link is now `link_used`), a new life, Resend locked again.
fn reissue(options: &MockOptions, request: &mut EmailRequest, code: String) {
    request.link = token();
    request.code = code;
    request.expires = Instant::now() + options.code_ttl;
    request.resend_at = Instant::now() + options.resend_wait;
    request.attempts_left = ATTEMPTS;
}

fn email_answer(options: &MockOptions, request_id: &str, request: &EmailRequest) -> Response {
    println!(
        "[mock-account] sign-in code for {}: {}",
        request.email, request.code
    );
    json_response(
        200,
        json!({
            "request_id": request_id,
            "expires_in": options.code_ttl.as_secs(),
            "resend_after": options.resend_wait.as_secs(),
            "code_length": 6,
        }),
    )
}

fn email_start(state: &mut State, value: &Value) -> Response {
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    if !APP_CLIENTS.contains(&get("client_id")) {
        return failure(
            400,
            "unknown_client",
            "This app is not known to the server.",
            json!({}),
        );
    }
    let email = get("email").trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return failure(
            400,
            "invalid_email",
            "That email address does not look right.",
            json!({}),
        );
    }
    let install = value
        .get("install_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if install.as_deref().is_some_and(|id| !valid_install_id(id)) {
        return failure(
            400,
            "bad_install_id",
            "The install id is malformed.",
            json!({}),
        );
    }
    // `intent` only picks the mail's words and an unknown `platform` is stored as nothing: neither is an error.
    if get("secret_hash").len() != 43 {
        return failure(
            400,
            "invalid_request",
            "The sign-in request is incomplete.",
            json!({}),
        );
    }
    // One wait: the same address from the same install while its code still works.
    let held = install.as_deref().and_then(|install| {
        state
            .email_requests
            .values()
            // Only while a usable code exists: one whose tries are used up is no reason to wait.
            .filter(|r| {
                r.email == email && !r.spent && r.expires > Instant::now() && r.attempts_left > 0
            })
            .find(|r| r.install.as_deref() == Some(install))
    });
    if let Some(live) = held {
        let wait = seconds_until(live.expires);
        return failure(
            429,
            "code_already_sent",
            &format!(
                "A sign-in code was already sent to this address. Use it, or try again in {} minutes.",
                wait.div_ceil(60).max(1)
            ),
            json!({"retry_after": wait}),
        );
    }
    if let Some(refused) = over_the_limit(state, &email) {
        return refused;
    }
    let options = state.options.clone();
    let request_id = token();
    let request = EmailRequest {
        email,
        secret_hash: get("secret_hash").to_owned(),
        code: new_code(state),
        link: token(),
        started: Instant::now(),
        expires: Instant::now() + options.code_ttl,
        resend_at: Instant::now() + options.resend_wait,
        attempts_left: ATTEMPTS,
        spent: false,
        install,
    };
    let answer = email_answer(&options, &request_id, &request);
    mailed(state, &request.email);
    state.email_requests.insert(request_id, request);
    answer
}

/// The request named by `request_id`, if this caller holds its secret and it is not spent.
fn own_request<'a>(
    state: &'a mut State,
    value: &Value,
) -> Result<(String, &'a mut EmailRequest), Response> {
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    let id = get("request_id").to_owned();
    let hash = secret_hash(get("secret"));
    match state.email_requests.get_mut(&id) {
        Some(request) if request.secret_hash == hash && !request.spent => Ok((id, request)),
        _ => Err(failure(
            400,
            "invalid_request",
            "This sign-in request is no longer valid. Start again.",
            json!({}),
        )),
    }
}

fn email_resend(state: &mut State, value: &Value) -> Response {
    let options = state.options.clone();
    let (id, request) = match own_request(state, value) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if request.started.elapsed() > Duration::from_secs(3600) {
        return failure(
            400,
            "invalid_request",
            "This sign-in request has ended. Start again.",
            json!({}),
        );
    }
    if request.resend_at > Instant::now() {
        let wait = seconds_until(request.resend_at);
        return failure(
            429,
            "too_many_requests",
            "A new code can be sent once this one has expired.",
            json!({"retry_after": wait}),
        );
    }
    let email = request.email.clone();
    if let Some(refused) = over_the_limit(state, &email) {
        return refused;
    }
    let code = new_code(state);
    let Some(request) = state.email_requests.get_mut(&id) else {
        return failure(
            400,
            "invalid_request",
            "This sign-in request is no longer valid. Start again.",
            json!({}),
        );
    };
    reissue(&options, request, code);
    let answer = email_answer(&options, &id, request);
    mailed(state, &email);
    answer
}

/// `/auth/email/verify`, its checks in the server's order: (1) the request exists and is unused and (2) the secret is
/// its own, else `invalid_request`; (3) it has not expired, else `code_expired` (whatever was sent); (4) the code (no
/// tries left: `too_many_attempts`; wrong: `invalid_code` with the tries left, or `too_many_attempts` on the last) or the
/// link (wrong or replaced by a Resend: `link_used`); a right one is taken, the request spent; (5) then a banned account
/// is `account_banned` (its request stays spent); (6) the tokens.
fn email_verify(state: &mut State, value: &Value) -> Response {
    let options = state.options.clone();
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    let (code, link) = (get("code").to_owned(), get("link_token").to_owned());
    let (_, request) = match own_request(state, value) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if options.expired_codes || request.expires <= Instant::now() {
        return failure(
            400,
            "code_expired",
            "This code has expired. Get a new one.",
            json!({}),
        );
    }
    if link.is_empty() {
        let too_many = || {
            failure(
                400,
                "too_many_attempts",
                "Too many wrong codes. Send a new code to try again.",
                json!({}),
            )
        };
        if request.attempts_left == 0 {
            return too_many();
        }
        if options.wrong_codes || code != request.code {
            request.attempts_left -= 1;
            if request.attempts_left == 0 {
                return too_many();
            }
            return failure(
                400,
                "invalid_code",
                "That code is not right.",
                json!({"attempts_left": request.attempts_left}),
            );
        }
    } else if link != request.link {
        return failure(
            400,
            "link_used",
            "This sign-in link was already used.",
            json!({}),
        );
    }
    // The right code or link is taken and the request spent; only then is a ban checked.
    request.spent = true;
    let email = request.email.clone();
    let install = request.install.clone();
    if options
        .banned
        .iter()
        .any(|banned| banned.eq_ignore_ascii_case(&email))
    {
        return failure(403, "account_banned", "This account is closed.", json!({}));
    }
    let u = user(state, &email);
    issue(state, u, None, install)
}

fn is_practice(state: &State, email: &str) -> bool {
    let email = email.to_ascii_lowercase();
    state
        .options
        .practice
        .iter()
        .any(|practice| practice.to_ascii_lowercase() == email)
}

/// `POST /api/tickets`. A practice account is refused here, after the trust list and device registration but before
/// any sealed return can be uploaded; other accounts meet the mock's test-TIN refusal because it carries no successful
/// relay path.
fn ticket(r: &Request, state: &mut State) -> Response {
    state.ticket_posts += 1;
    let bearer = r
        .headers
        .get("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    let Some(grant) = state
        .grants
        .iter()
        .find(|g| g.access == bearer && g.access_expires > Instant::now())
    else {
        return json_response(
            401,
            json!({"error":{"code":"invalid_token","message":"The sign-in token is not valid."}}),
        );
    };
    let practice = is_practice(state, &grant.user.email);
    if state.options.grant_tickets {
        println!("[mock-account] ticket granted for the fail-closed proof");
        return json_response(
            200,
            json!({"ticket":"mock-ticket","jti":"mock-jti","expires_at":2_000_000_000}),
        );
    }
    if practice {
        println!("[mock-account] ticket refused: account_practice");
        return json_response(
            403,
            json!({"error":{"code":"account_practice","message":PRACTICE_REFUSAL}}),
        );
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    if let Some((root, branch)) = body
        .get("tin")
        .and_then(Value::as_str)
        .and_then(parse_combined_tin)
    {
        let account = &grant.user.id;
        if let Some(share) = live_share(state, account, &root, &branch) {
            if share.role == "view" {
                println!("[mock-account] ticket refused: tin_view_only");
                return json_response(
                    403,
                    json!({"error":{"code":"tin_view_only","message":VIEW_ONLY_REFUSAL}}),
                );
            }
            if share.role == "file" {
                let owner = state.claims.iter().find(|claim| {
                    claim.account == share.owner_account
                        && claim.root == root
                        && claim.branch == branch
                });
                match owner.map(|claim| &claim.state) {
                    Some(TinState::Approved) => {}
                    Some(TinState::Paused) => {
                        println!("[mock-account] ticket refused: tin_paused");
                        return json_response(
                            403,
                            json!({"error":{"code":"tin_paused","message":PAUSED_MESSAGE}}),
                        );
                    }
                    _ => {
                        println!("[mock-account] ticket refused: tin_unverified");
                        return json_response(
                            403,
                            json!({"error":{"code":"tin_unverified","message":"This TIN is not verified on your account."}}),
                        );
                    }
                }
            }
        } else if latest_ask(state, account, &root, &branch)
            .is_some_and(|ask| matches!(ask.state.as_str(), "view" | "file"))
        {
            println!("[mock-account] ticket refused: tin_share_ended");
            return json_response(
                403,
                json!({"error":{"code":"tin_share_ended","message":SHARE_ENDED_REFUSAL}}),
            );
        }
    }
    json_response(
        403,
        json!({"error":{"code":"tin_test_only","message":"This TIN is for testing only; Buwiz never sends it to the BIR."}}),
    )
}

/// `POST /api/devices` with the bearer token. One registration per sign-in (`409 device_registered`); with an install
/// id one row per account and install, updated in place (same id) by a later sign-in; `install_mismatch` when the
/// sign-in named another install.
fn register_device(r: &Request, state: &mut State, value: &Value) -> Response {
    let bearer = r
        .headers
        .get("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    let Some(grant) = state
        .grants
        .iter()
        .find(|g| g.access == bearer && g.access_expires > Instant::now())
    else {
        return oauth(401, "invalid_token", "invalid access token");
    };
    let (session, user_id, granted) = (
        grant.session.clone(),
        grant.user.id.clone(),
        grant.install.clone(),
    );
    let get = |k: &str| value.get(k).and_then(Value::as_str).unwrap_or_default();
    let install = value
        .get("install_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if get("public_key").is_empty() {
        return failure(
            400,
            "invalid_request",
            "The device registration is incomplete.",
            json!({}),
        );
    }
    if install.as_deref().is_some_and(|id| !valid_install_id(id)) {
        return failure(
            400,
            "bad_install_id",
            "The install id is malformed.",
            json!({}),
        );
    }
    if granted.is_some() && granted != install {
        return failure(
            400,
            "install_mismatch",
            "This sign-in was made on another install.",
            json!({}),
        );
    }
    // A sign-in without an install id may not take an install whose device belongs to another live sign-in.
    if granted.is_none()
        && let Some(install) = &install
        && let Some(row) = state.registered.get(&(user_id.clone(), install.clone()))
        && row.session != session
        && state
            .grants
            .iter()
            .any(|g| g.session == row.session && g.refresh_expires > Instant::now())
    {
        return failure(
            409,
            "install_in_use",
            "This device belongs to another sign-in.",
            json!({}),
        );
    }
    if state.registered_sessions.contains(&session) {
        return failure(
            409,
            "device_registered",
            "This sign-in has already added its device.",
            json!({}),
        );
    }
    state.registered_sessions.insert(session.clone());
    let platform = Some(get("platform"))
        .filter(|p| PLATFORMS.contains(p))
        .unwrap_or_default()
        .to_owned();
    let key = (user_id, install.unwrap_or_else(token));
    let id = state
        .registered
        .get(&key)
        .map(|row| row.id.clone())
        .unwrap_or_else(token);
    state.registered.insert(
        key,
        DeviceRow {
            id: id.clone(),
            session: session.clone(),
            platform,
            name: get("name").to_owned(),
        },
    );
    json_response(200, json!({"id": id}))
}

// ------------------------------------------------------------------ the account's TINs (TRACK-D-CONTRACT.md)

const PROFILE_PERMISSIONS: [&str; 3] = ["profile.view", "filing.prepare", "filing.submit"];
const OPEN_PERMISSIONS: [&str; 2] = ["profile.view", "filing.prepare"];
const VIEW_PERMISSIONS: [&str; 1] = ["profile.view"];
const PAUSED_MESSAGE: &str = "Sending is paused for this TIN. Write to support@buwiz.com.";
const NEEDS_FIX_PREFIX: &str = "Sent back for a fix: ";
const NEEDS_FIX_NO_REASON: &str =
    "Sent back for a fix. See what to change on My TINs at account.buwiz.com.";
const TEST_TIN_MESSAGE: &str =
    "A test TIN: every send is a test send. Test send: not filed. Nothing reached the BIR.";
const TEST_TIN_REFUSED: &str = "This TIN is reserved for testing: only Buwiz staff add test TINs. If it is yours, write to support@buwiz.com.";

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// The API's error: `{"error": {"code": …, "message": …}}` (the account and filing API's shape, not the sign-in's).
fn api_error(status: u16, code: &str, message: &str) -> Response {
    json_response(status, json!({"error": {"code": code, "message": message}}))
}

/// A TIN with its branch in one field, as the account site reads it: 9 digits for head office, 12 or 14 with the
/// branch; anything between the digits ignored. `(root, 5-digit branch)`.
fn parse_combined_tin(raw: &str) -> Option<(String, String)> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let branch = match digits.len() {
        9 => "00000".to_owned(),
        12 => format!("00{}", &digits[9..]),
        14 => digits[9..].to_owned(),
        _ => return None,
    };
    Some((digits[..9].to_owned(), branch))
}

fn dashed_tin(root: &str, branch: &str) -> String {
    format!("{}-{}-{}-{branch}", &root[..3], &root[3..6], &root[6..])
}

/// The grant a request's bearer token names: `(session, account, scope)`; `401 invalid_token` otherwise.
fn api_bearer(r: &Request, state: &State) -> Result<(String, String, String), Response> {
    let bearer = r
        .headers
        .get("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    state
        .grants
        .iter()
        .find(|g| !bearer.is_empty() && g.access == bearer && g.access_expires > Instant::now())
        .map(|g| (g.session.clone(), g.user.id.clone(), g.scope.clone()))
        .ok_or_else(|| api_error(401, "invalid_token", "sign in again"))
}

/// One limit per sign-in: `limit` calls in `window`; past it `429 rate_limited` with `Retry-After` (whole seconds
/// until the oldest call leaves the window, at least one) and the server's words. A refused call is not counted.
fn per_sign_in(
    calls: &mut HashMap<String, Vec<Instant>>,
    session: &str,
    limit: usize,
    window: Duration,
) -> Option<Response> {
    let made = calls.entry(session.to_owned()).or_default();
    made.retain(|at| at.elapsed() < window);
    if made.len() >= limit {
        let oldest = made.iter().min().copied().unwrap_or_else(Instant::now);
        let seconds = seconds_until(oldest + window).max(1);
        let minutes = seconds.div_ceil(60);
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        let mut refused = api_error(
            429,
            "rate_limited",
            &format!("Too many requests. Try again in {minutes} {unit}."),
        );
        refused.headers.push(("retry-after", seconds.to_string()));
        return Some(refused);
    }
    made.push(Instant::now());
    None
}

fn account_email<'a>(state: &'a State, account: &str) -> Option<&'a str> {
    state
        .users
        .values()
        .find(|user| user.id == account)
        .map(|user| user.email.as_str())
}

fn is_banned(state: &State, email: &str) -> bool {
    state
        .options
        .banned
        .iter()
        .any(|banned| banned.eq_ignore_ascii_case(email))
}

/// The bearer account of a confirmation read, after the same token check as the other API rows.
/// Only the BIR app's scope reads the feed; a banned account is closed even when a token remains.
fn confirmation_account<'a>(
    r: &Request,
    state: &'a State,
) -> Result<(String, String, String), Response> {
    let (session, account, scope) = api_bearer(r, state)?;
    if scope != SCOPE_APP {
        return Err(api_error(
            403,
            "insufficient_scope",
            "This token may not read BIR confirmations.",
        ));
    }
    let Some(email) = account_email(state, &account) else {
        return Err(api_error(401, "invalid_token", "sign in again"));
    };
    if is_banned(state, email) {
        return Err(api_error(403, "account_banned", "This account is closed."));
    }
    Ok((session, account, email.to_owned()))
}

/// Whether TIN_MAIL lets this account read this row now. Ending the TIN row hides the
/// confirmation without deleting it; an approved row's confirmations stay listed while it is
/// paused. Practice accounts and test TINs never carry confirmations.
fn confirmation_visible(state: &State, row: &BirConfirmation, account: &str, email: &str) -> bool {
    tin_mail_sees(state, email)
        && row.account == account
        && !is_practice(state, email)
        && !TEST_ROOTS.contains(&row.root.as_str())
        && state.claims.iter().any(|claim| {
            claim.id == row.profile_id
                && claim.account == account
                && claim.root == row.root
                && claim.branch == row.branch
                && matches!(claim.state, TinState::Approved | TinState::Paused)
        })
}

/// One confirmation as `reader` sees it; `owner` is the account of the TIN. The ticket is there only for the account
/// that sent the return, and a send of neither came through a share.
fn confirmation_json(row: &BirConfirmation, reader: &str, owner: &str) -> Value {
    let sent_by = |email: &str| {
        row.ticket_account_email
            .as_deref()
            .is_none_or(|sender| sender.eq_ignore_ascii_case(email))
    };
    json!({
        "id": row.id,
        "profile_id": row.profile_id,
        "tin": dashed_tin(&row.root, &row.branch),
        "file_name": row.file_name,
        "form_type": row.form_type,
        "period": row.period,
        "bir_received_at": row.bir_received_at,
        "received_at": row.received_at,
        "stored_at": confirmation_stored_at(row),
        "size_bytes": row.raw.len(),
        "ticket": row.ticket.as_ref().filter(|_| sent_by(reader)),
        "sent_through_share": row.ticket.is_some() && !sent_by(reader) && !sent_by(owner),
    })
}

fn confirmation_stored_at(row: &BirConfirmation) -> i64 {
    row.stored_at_micros.div_euclid(1_000_000)
}

fn confirmation_cursor(row: &BirConfirmation) -> String {
    data_encoding::BASE64.encode(format!("{}:{}", confirmation_stored_at(row), row.id).as_bytes())
}

/// The server cursor: standard base64 of `<stored_at unix seconds>:<UUID>`. The app must treat
/// it as opaque; the mock validates it exactly enough to prove malformed and impossible times are 400.
fn parse_confirmation_cursor(text: &str) -> Option<(i64, String)> {
    let decoded = data_encoding::BASE64.decode(text.as_bytes()).ok()?;
    let text = std::str::from_utf8(&decoded).ok()?;
    let (seconds, id) = text.split_once(':')?;
    let seconds = seconds.parse::<i64>().ok()?;
    let id = Uuid::parse_str(id).ok()?.to_string();
    let time = chrono::DateTime::from_timestamp(seconds, 0)?;
    // The server's clock type spans the years -9999 through 9999; a number outside every
    // representable range is a malformed cursor even when this platform's wider type parses it.
    if !(-9999..=9999).contains(&time.year()) {
        return None;
    }
    Some((seconds, id))
}

fn confirmation_not_found() -> Response {
    api_error(404, "not_found", "This confirmation was not found.")
}

fn confirmation_bad_cursor() -> Response {
    api_error(
        400,
        "bad_request",
        "This page marker is not one Buwiz gave.",
    )
}

fn visible_confirmations<'a>(
    state: &'a State,
    account: &str,
    email: &str,
) -> Vec<(&'a BirConfirmation, Value)> {
    let mut rows: Vec<&BirConfirmation> = state
        .confirmations
        .iter()
        .filter(|row| confirmation_visible(state, row, account, email))
        .collect();
    rows.sort_by(|a, b| {
        (confirmation_stored_at(b), b.id.as_str()).cmp(&(confirmation_stored_at(a), a.id.as_str()))
    });
    rows.into_iter()
        .map(|row| (row, confirmation_json(row, email, email)))
        .collect()
}

fn confirmation_read_limit(
    r: &Request,
    state: &mut State,
) -> Result<(String, String, String), Response> {
    let (session, account, email) = confirmation_account(r, state)?;
    let limit = state.options.confirmation_reads;
    if let Some(refused) = per_sign_in(
        &mut state.confirmation_reads,
        &session,
        limit,
        CONFIRMATION_READS_WINDOW,
    ) {
        return Err(refused);
    }
    Ok((session, account, email.to_owned()))
}

/// `GET /api/bir-confirmations`: 50 a page, newest `(stored_at, id)` first. A cursor names the last
/// row of the page before it; only the tuple strictly before it continues the descending walk. With `mail=1` a server
/// that has Mail gives lent and test letters too, or those of one row (`profile_id`).
fn bir_confirmations(r: &Request, state: &mut State, query: &HashMap<String, String>) -> Response {
    let (_, account, email) = match confirmation_read_limit(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    let cursor = match query.get("cursor") {
        Some(cursor) => match parse_confirmation_cursor(cursor) {
            Some(cursor) => Some(cursor),
            None => return confirmation_bad_cursor(),
        },
        None => None,
    };
    let with_mail = state.options.mail && query.get("mail").is_some_and(|mail| mail == "1");
    let mut rows = if with_mail {
        let profile_id = query.get("profile_id").map(String::as_str);
        mail::letters(state, &account, &email, profile_id)
    } else {
        visible_confirmations(state, &account, &email)
    };
    if let Some((seconds, id)) = cursor {
        rows.retain(|(row, _)| {
            confirmation_stored_at(row) < seconds
                || (confirmation_stored_at(row) == seconds && row.id.as_str() < id.as_str())
        });
    }
    let more = rows.len() > CONFIRMATION_PAGE;
    rows.truncate(CONFIRMATION_PAGE);
    let next_cursor = if more {
        rows.last().map(|(row, _)| confirmation_cursor(row))
    } else {
        None
    };
    let confirmations: Vec<Value> = rows.into_iter().map(|(_, item)| item).collect();
    json_response(
        200,
        json!({"confirmations": confirmations, "next_cursor": next_cursor}),
    )
}

fn confirmation_row<'a>(
    state: &'a State,
    account: &str,
    email: &str,
    id: &str,
) -> Option<(&'a BirConfirmation, Value)> {
    let id = Uuid::parse_str(id).ok()?.to_string();
    let rows = if state.options.mail {
        mail::letters(state, account, email, None)
    } else {
        visible_confirmations(state, account, email)
    };
    rows.into_iter().find(|(row, _)| row.id == id)
}

/// `GET /api/bir-confirmations/{id}`: a malformed id, another account's row and a row TIN_MAIL
/// does not show are the same 404.
fn bir_confirmation(r: &Request, state: &mut State, id: &str) -> Response {
    let (_, account, email) = match confirmation_read_limit(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    let Some((_, item)) = confirmation_row(state, &account, &email, id) else {
        return confirmation_not_found();
    };
    json_response(200, json!({"confirmation": item}))
}

/// `GET /api/bir-confirmations/{id}/raw`: exact stored bytes, at most the protocol cap.
fn bir_confirmation_raw(r: &Request, state: &mut State, id: &str) -> Response {
    let (_, account, email) = match confirmation_read_limit(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    let Some((row, _)) = confirmation_row(state, &account, &email, id) else {
        return confirmation_not_found();
    };
    bytes_response(200, "message/rfc822", row.raw.clone())
}

fn json_i64(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

fn json_text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn lab_error(message: &str) -> Response {
    api_error(400, "bad_request", message)
}

/// `POST /lab/bir-confirmations`, loopback only and never part of the account protocol: put one
/// already-received mail into the mock. This is how an e2e proof reaches the real feed read without
/// implementing a relay that can send mail into Buwiz. Without `raw_base64` the mock writes the mail, from
/// `form_type` and `period`. A letter for a test TIN is a test letter (`"test": true` says that it is meant to be one).
fn lab_insert_confirmation(r: &Request, state: &mut State, value: &Value) -> Response {
    if !r.peer.is_loopback() {
        return api_error(404, "not_found", "no such endpoint");
    }
    let Some(email) = json_text(value, "account_email") else {
        return lab_error("account_email is required");
    };
    let Some(user) = state
        .users
        .values()
        .find(|user| user.email.eq_ignore_ascii_case(&email))
        .cloned()
    else {
        return lab_error("the account has not signed in to this mock");
    };
    let Some(tin) = json_text(value, "tin") else {
        return lab_error("tin is required");
    };
    let Some((root, branch)) = parse_combined_tin(&tin) else {
        return lab_error("tin is malformed");
    };
    let test = mail::is_test_tin(&root);
    if value["test"] == true && !test {
        return lab_error("only a test TIN gets a test letter");
    }
    let claim_id = match state
        .claims
        .iter()
        .find(|claim| claim.account == user.id && claim.root == root && claim.branch == branch)
    {
        Some(claim) => claim.id.clone(),
        // The lab fixture stages the server state a real confirmation presupposes: an approved
        // account TIN row. This loopback-only test state is never a protocol mutation endpoint.
        None => {
            let name =
                json_text(value, "registered_name").unwrap_or_else(|| "FIXTURE TAXPAYER".into());
            upsert_claim(
                state,
                &user.email,
                &format!("{root}{branch}"),
                &name,
                TinState::Approved,
            )
        }
    };
    let form_type = json_text(value, "form_type");
    let period = json_text(value, "period");
    let mut file_name = json_text(value, "file_name");
    let mut bir_received_at = json_i64(value, "bir_received_at");
    let raw = match (json_text(value, "raw_base64"), &form_type, &period) {
        (Some(raw_base64), _, _) => match decode_b64(&raw_base64) {
            Some(raw) => raw,
            None => return lab_error("raw_base64 is not standard base64"),
        },
        (None, Some(form_type), Some(period)) => {
            let file_name =
                file_name.get_or_insert_with(|| format!("{root}{branch}-{form_type}-{period}.xml"));
            let got = *bir_received_at.get_or_insert_with(unix_now);
            mail::written(&root, file_name, got)
        }
        _ => return lab_error("raw_base64 is required, or form_type and period"),
    };
    if raw.len() > RAW_CONFIRMATION_LIMIT {
        return lab_error("the raw confirmation is over the protocol cap");
    }
    let id = match json_text(value, "id") {
        Some(id) => match Uuid::parse_str(&id) {
            Ok(id) => id.to_string(),
            Err(_) => return lab_error("id is not a UUID"),
        },
        None => Uuid::new_v4().to_string(),
    };
    if state.confirmations.iter().any(|row| row.id == id) {
        return api_error(
            409,
            "conflict",
            "a confirmation with this id already exists",
        );
    }
    let now = unix_now();
    let now_micros = now.saturating_mul(1_000_000);
    let stored_at_micros = json_i64(value, "stored_at_micros")
        .or_else(|| json_i64(value, "stored_at").map(|seconds| seconds.saturating_mul(1_000_000)))
        .unwrap_or(now_micros);
    let ticket = json_text(value, "ticket").filter(|_| !test);
    let row = BirConfirmation {
        id,
        account: user.id,
        profile_id: claim_id,
        root,
        branch,
        file_name,
        form_type,
        period,
        bir_received_at,
        received_at: json_i64(value, "received_at")
            .unwrap_or_else(|| stored_at_micros.div_euclid(1_000_000)),
        stored_at_micros,
        ticket_account_email: ticket.as_ref().map(|_| {
            json_text(value, "ticket_account_email").unwrap_or_else(|| user.email.clone())
        }),
        ticket,
        raw,
    };
    state.confirmations.push(row.clone());
    json_response(
        201,
        json!({"confirmation": confirmation_json(&row, &user.email, &user.email)}),
    )
}

/// The account site the rows link to: the option's, else this mock's own address.
fn account_origin(r: &Request, state: &State) -> String {
    state.options.account_origin.clone().unwrap_or_else(|| {
        let host = r
            .headers
            .get("host")
            .map(String::as_str)
            .unwrap_or("localhost:3008");
        format!("http://{host}")
    })
}

/// The sharing rows one claim carries in `include=all`, resolved before the
/// row is built so borrow checking never crosses the list build.
#[derive(Clone, Default)]
struct SharingRow {
    access_request: Option<AccessAsk>,
    shared: Option<ShareGrant>,
    owner_state: Option<TinState>,
    owner_activated_at: Option<i64>,
}

/// The sharing state of `claim` as this account sees it: its latest ask, its
/// live share, and the owner row that decides whether a file share can send.
fn sharing_row(state: &State, claim: &Claim) -> SharingRow {
    let shared = state
        .shares
        .iter()
        .find(|share| {
            share.grantee_account == claim.account
                && share.root == claim.root
                && share.branch == claim.branch
        })
        .cloned();
    let access_request = state
        .asks
        .iter()
        .rev()
        .find(|ask| {
            ask.asker_account == claim.account
                && ask.root == claim.root
                && ask.branch == claim.branch
        })
        .cloned();
    let owner = shared.as_ref().and_then(|share| {
        state.claims.iter().find(|owner| {
            owner.account == share.owner_account
                && owner.root == share.root
                && owner.branch == share.branch
        })
    });
    SharingRow {
        access_request,
        shared,
        owner_state: owner.map(|claim| claim.state.clone()),
        owner_activated_at: owner.and_then(|claim| claim.activated_at),
    }
}

/// One claim as `include=all` lists it (the server's `listed_json`): `next` from the same standing as `status`, so
/// `next == "fix"` exactly when the BIR app's row has an `action` and `next == "send"` exactly when `can_send`. Only
/// the BIR app (`full`) sees the TIN, the filing permissions, the links and the note.
fn listed_row(
    claim: &Claim,
    full: bool,
    origin: &str,
    owned_elsewhere: bool,
    with_details: bool,
    details: Option<&DetailsRow>,
    sharing: SharingRow,
) -> Value {
    let file_standing = sharing.shared.as_ref().is_some_and(|share| {
        share.role == "file" && matches!(sharing.owner_state, Some(TinState::Approved))
    });
    let (status, can_send, next, message) = if file_standing {
        (
            "approved",
            true,
            "send",
            "Active. You can send returns for this TIN.".to_owned(),
        )
    } else {
        match &claim.state {
            TinState::Approved => (
                "approved",
                true,
                "send",
                "Active. You can send returns for this TIN.".to_owned(),
            ),
            TinState::Paused => ("paused", false, "wait", PAUSED_MESSAGE.to_owned()),
            TinState::Pending => (
                "pending",
                false,
                "wait",
                "Waiting for review, usually within one business day.".to_owned(),
            ),
            TinState::Unverified => (
                "unverified",
                false,
                "fix",
                "Not verified. Verify it with its papers to send returns.".to_owned(),
            ),
            TinState::NeedsFix { reasons, .. } if reasons.is_empty() => {
                ("needs_fix", false, "fix", NEEDS_FIX_NO_REASON.to_owned())
            }
            TinState::NeedsFix { reasons, .. } => (
                "needs_fix",
                false,
                "fix",
                format!(
                    "{NEEDS_FIX_PREFIX}{}",
                    reasons
                        .iter()
                        .map(|(_, sentence)| sentence.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            ),
        }
    };
    let action = if file_standing {
        None
    } else {
        match &claim.state {
            TinState::Unverified => Some(("Verify to send", "verify")),
            TinState::NeedsFix { .. } => Some(("Fix and send again", "fix")),
            _ => None,
        }
    };
    let permissions: &[&str] = match (full, can_send) {
        (true, true) => &PROFILE_PERMISSIONS,
        (true, false) => &OPEN_PERMISSIONS,
        (false, _) => &VIEW_PERMISSIONS,
    };
    let mut row = json!({
        "id": claim.id,
        "tin_masked": format!("***-***-{}-{}", &claim.root[6..], claim.branch),
        "registered_name": claim.registered_name,
        "activated_at": if file_standing {
            sharing.owner_activated_at
        } else {
            claim.activated_at.filter(|_| matches!(claim.state, TinState::Approved | TinState::Paused))
        },
        "permissions": permissions,
        "status": status,
        "can_send": can_send,
        "next": next,
        "message": message,
        "action": match action {
            Some((label, page)) if full => json!({"label": label, "url": format!("{origin}/tins/claims/{}/{page}", claim.id)}),
            _ => Value::Null,
        },
    });
    if full {
        row["tin"] = json!(dashed_tin(&claim.root, &claim.branch));
    }
    if TEST_ROOTS.contains(&claim.root.as_str()) {
        row["test_only"] = json!(true);
        if can_send {
            row["message"] = json!(TEST_TIN_MESSAGE);
        }
    }
    if let TinState::NeedsFix { reasons, note } = &claim.state {
        row["reasons"] = json!(
            reasons
                .iter()
                .map(|(_, sentence)| sentence)
                .collect::<Vec<_>>()
        );
        row["reason_codes"] = json!(reasons.iter().map(|(code, _)| code).collect::<Vec<_>>());
        row["note"] = json!(note.as_deref().filter(|_| full));
    }
    if full {
        row["owned_elsewhere"] = json!(owned_elsewhere);
        row["access_request"] = sharing
            .access_request
            .as_ref()
            .map(|ask| {
                json!({
                    "state": ask.state,
                    "asked_at": ask.asked_at,
                    "answered_at": ask.answered_at,
                })
            })
            .unwrap_or(Value::Null);
        row["shared"] = sharing
            .shared
            .as_ref()
            .map(|share| json!({"role": share.role, "since": share.since}))
            .unwrap_or(Value::Null);
        if with_details {
            row["details"] = details_carrier(claim, details);
            row["details_version"] = json!(details.map(|d| d.version).unwrap_or(0));
            row["details_updated_at"] = details
                .and_then(|d| d.updated_at)
                .map_or(Value::Null, |at| json!(at));
        }
    }
    row
}

/// The details object as answers carry it: the stored fields plus the row's
/// names read-only (D24). A trade name of none is absent, never an empty
/// string. Before the first write only the names are there.
fn details_carrier(claim: &Claim, details: Option<&DetailsRow>) -> Value {
    let mut object = details.map(|d| d.fields.clone()).unwrap_or_default();
    object.insert("registered_name".to_owned(), json!(claim.registered_name));
    if !claim.trade_name.is_empty() {
        object.insert("trade_name".to_owned(), json!(claim.trade_name));
    }
    if details.is_none() {
        // A personal claim is an individual taxpayer; before the first details
        // write the row already says so, the way the account's own rows do.
        object.insert(
            "taxpayer_type".to_owned(),
            json!(if claim.kind == "personal" {
                "individual"
            } else {
                ""
            }),
        );
    }
    Value::Object(object)
}

/// The explicit list of details fields (section 9); anything else is refused.
const DETAILS_FIELDS: [&str; 10] = [
    "taxpayer_type",
    "registered_name",
    "trade_name",
    "registered_address",
    "zip_code",
    "rdo_code",
    "phone",
    "email",
    "line_of_business",
    "birth_date",
];

fn bad_field(field: &str, message: &str) -> Response {
    json_response(
        400,
        json!({"error": {"code": "bad_field", "message": message}, "field": field}),
    )
}

/// Validate one details value against section 9's rules. `Ok(None)` means the
/// field is absent after trimming; `Ok(Some)` is the normalized value. The
/// branch facts keep an empty string because it is a deliberate blank override,
/// distinct from an omitted inherited field. `taxpayer_type` is the type the
/// write leaves behind, for the birth-date rule.
fn validate_details_field(
    field: &str,
    value: &Value,
    taxpayer_type: Option<&str>,
) -> Result<Option<Value>, Response> {
    if value.is_null() {
        // Outside the two names, null is the same as omitting the field.
        return Ok(None);
    }
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        _ => return Err(bad_field(field, &format!("`{field}` must be text."))),
    };
    let too_long =
        |bytes: usize| bad_field(field, &format!("`{field}` can be {bytes} bytes at most."));
    match field {
        "taxpayer_type" => match text.as_str() {
            "individual" | "corporation" | "partnership" | "cooperative" | "estate" | "trust" => {
                Ok(Some(json!(text)))
            }
            _ => Err(bad_field(
                field,
                "`taxpayer_type` must be one of individual, corporation, partnership, cooperative, estate, trust.",
            )),
        },
        "registered_name" => {
            if text.is_empty() {
                return Err(bad_field(field, "The registered name is never cleared."));
            }
            if text.len() > MAX_NAME_BYTES {
                return Err(too_long(MAX_NAME_BYTES));
            }
            Ok(Some(json!(text)))
        }
        "trade_name" => {
            if text.len() > MAX_NAME_BYTES {
                return Err(too_long(MAX_NAME_BYTES));
            }
            // Empty means none: stored as absent.
            Ok((!text.is_empty()).then(|| json!(text)))
        }
        "registered_address" => {
            if text.len() > 500 {
                return Err(too_long(500));
            }
            // A branch can deliberately override its inherited address with
            // a blank; unlike omission, that blank is a value of its own.
            Ok(Some(json!(text)))
        }
        "zip_code" => {
            if text.is_empty() {
                return Ok(Some(json!(text)));
            }
            if text.len() != 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad_field(field, "The ZIP code must be exactly 4 digits."));
            }
            Ok(Some(json!(text)))
        }
        "rdo_code" => {
            if text.is_empty() {
                return Ok(Some(json!(text)));
            }
            if crate::reference::get_rdo(&text).is_none() {
                return Err(bad_field(
                    field,
                    "The RDO must be a code in the official list.",
                ));
            }
            Ok(Some(json!(text)))
        }
        "phone" => {
            if text.is_empty() {
                return Ok(Some(json!(text)));
            }
            if text.len() > 32 {
                return Err(bad_field(
                    field,
                    "The phone number can be 32 characters at most.",
                ));
            }
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            let mobile = digits.len() == 11 && digits.starts_with("09")
                || digits.len() == 12 && digits.starts_with("639");
            let landline = (9..=11).contains(&digits.len()) && digits.starts_with('0') && !mobile;
            if !mobile && !landline {
                return Err(bad_field(
                    field,
                    "The phone number must be a Philippine mobile or landline number.",
                ));
            }
            Ok(Some(json!(text)))
        }
        "email" => {
            if text.is_empty() {
                return Ok(Some(json!(text)));
            }
            if text.len() > 254 {
                return Err(too_long(254));
            }
            if !email_shape(&text) {
                return Err(bad_field(
                    field,
                    "The email must be a name@host.domain address.",
                ));
            }
            Ok(Some(json!(text)))
        }
        "line_of_business" => {
            if text.len() > 200 {
                return Err(too_long(200));
            }
            Ok((!text.is_empty()).then(|| json!(text)))
        }
        "birth_date" => {
            if text.is_empty() {
                return Ok(None);
            }
            let Ok(date) = chrono::NaiveDate::parse_from_str(&text, "%Y-%m-%d") else {
                return Err(bad_field(
                    field,
                    "The birth date must be YYYY-MM-DD, a real date.",
                ));
            };
            let today = chrono::DateTime::from_timestamp(unix_now(), 0)
                .map(|now| now.date_naive())
                .unwrap_or_else(|| chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
            if date > today {
                return Err(bad_field(field, "The birth date cannot be in the future."));
            }
            if taxpayer_type != Some("individual") {
                return Err(bad_field(
                    field,
                    "A birth date belongs to an individual's profile only.",
                ));
            }
            Ok(Some(json!(text)))
        }
        _ => Err(bad_field(field, "Unknown details field.")),
    }
}

/// `name@host.domain` with no spaces; the mock's shape rule, deliberately
/// simple like the rest of its loopback surface.
fn email_shape(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    !name.is_empty()
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !text.chars().any(char::is_whitespace)
}

/// `GET /api/tax-profiles/{id}/details`. Before the first details write:
/// version 0, no write time, and the row's names read-only (D25). `{id}` is
/// the caller's own row, never a TIN; another account's id is the same 404 as
/// one that does not exist (D2/D9).
fn tax_profile_details_get(r: &Request, state: &State, id: &str) -> Response {
    let (_, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "The Buwiz app's sign-in is required.",
        );
    }
    let Some(claim) = state
        .claims
        .iter()
        .find(|claim| claim.account == account && claim.id == id)
    else {
        return api_error(404, "not_found", "No such tax profile.");
    };
    let details = state.details.get(&claim.id);
    json_response(
        200,
        json!({
            "version": details.map(|d| d.version).unwrap_or(0),
            "updated_at": details.and_then(|d| d.updated_at).map_or(Value::Null, |at| json!(at)),
            "details": details_carrier(claim, details),
        }),
    )
}

/// `PUT /api/tax-profiles/{id}/details` (section 9): replaces the whole
/// details object against the version last read. A stale version is `409
/// version_conflict` with `current`; a field outside the explicit list is
/// `400 unknown_field` with `field`; a bad value is `400 bad_field` with
/// `field`. Names change only while the row is `unverified`, written to the
/// row with the same write; a different name after that is `409 name_locked`.
fn tax_profile_details_put(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    state.details_puts += 1;
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "The Buwiz app's sign-in is required.",
        );
    }
    if let Some(refused) = per_sign_in(
        &mut state.details_writes,
        &session,
        DETAILS_WRITES_PER_SIGN_IN,
        DETAILS_WRITES_WINDOW,
    ) {
        return refused;
    }
    let bad = || {
        api_error(
            400,
            "bad_request",
            "Send a JSON object with version and details.",
        )
    };
    let Ok(Value::Object(body)) = serde_json::from_slice::<Value>(&r.body) else {
        return bad();
    };
    let version = match body.get("version") {
        Some(Value::Number(n)) => match n.as_u64() {
            Some(v) => v,
            None => {
                return bad_field("version", "`version` must be the version last read.");
            }
        },
        _ => return bad(),
    };
    let Some(Value::Object(incoming)) = body.get("details").cloned() else {
        return bad();
    };
    // Unknown fields are refused before any rule runs.
    for key in incoming.keys() {
        if !DETAILS_FIELDS.contains(&key.as_str()) {
            return json_response(
                400,
                json!({
                    "error": {
                        "code": "unknown_field",
                        "message": "The details store keeps only the explicit list of fields."
                    },
                    "field": key,
                }),
            );
        }
    }
    let Some(index) = state
        .claims
        .iter()
        .position(|claim| claim.account == account && claim.id == id)
    else {
        return api_error(404, "not_found", "No such tax profile.");
    };
    let stored = state.details.get(id).cloned().unwrap_or_default();
    if version != stored.version {
        let claim = state.claims[index].clone();
        let current_details = state.details.get(&claim.id);
        return json_response(
            409,
            json!({
                "error": {
                    "code": "version_conflict",
                    "message": "The profile details changed on another device. Read them again before writing."
                },
                "current": {
                    "version": stored.version,
                    "updated_at": stored.updated_at.map_or(Value::Null, |at| json!(at)),
                    "details": details_carrier(&claim, current_details),
                }
            }),
        );
    }
    // A test-scripted refusal answers before any rule runs: the drift it
    // stands for is a server stricter than every validator here.
    if let Some(position) = state
        .scripted_details_refusals
        .iter()
        .position(|(row, _, _)| row == id)
    {
        let (_, field, delay_ms) = state.scripted_details_refusals.remove(position);
        state
            .scripted_refusal_starts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        return bad_field(&field, "The server refuses this field.");
    }
    // The names: validated like POST, compared after trimming. A different
    // name on a row past unverified is `409 name_locked`; written to the row
    // with the details write otherwise.
    let claim = state.claims[index].clone();
    let mut new_registered = claim.registered_name.clone();
    let mut new_trade = claim.trade_name.clone();
    for field in ["registered_name", "trade_name"] {
        let Some(raw) = incoming.get(field) else {
            continue; // a name left out is unchanged
        };
        let row_value = if field == "registered_name" {
            claim.registered_name.clone()
        } else {
            claim.trade_name.clone()
        };
        let normalized = if raw.is_null() {
            if field == "registered_name" {
                return bad_field(field, "The registered name is never cleared.");
            }
            // trade_name null means none.
            String::new()
        } else {
            let checked = match validate_details_field(field, raw, None) {
                Ok(value) => value,
                Err(refused) => return refused,
            };
            let text = checked
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            if field == "registered_name" && text.is_empty() {
                return bad_field(field, "The registered name is never cleared.");
            }
            text
        };
        if normalized != row_value && claim.state != TinState::Unverified {
            return json_response(
                409,
                json!({
                    "error": {
                        "code": "name_locked",
                        "message": "The name is locked once the profile is verified."
                    }
                }),
            );
        }
        if field == "registered_name" {
            new_registered = normalized;
        } else {
            new_trade = normalized;
        }
    }
    // Validate the remaining fields. The birth-date rule reads the type the
    // write leaves behind (the PUT replaces the whole object).
    let mut fields: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut effective_type: Option<String> = None;
    for field in DETAILS_FIELDS {
        if matches!(field, "registered_name" | "trade_name" | "birth_date") {
            continue;
        }
        let Some(raw) = incoming.get(field) else {
            continue;
        };
        let checked = match validate_details_field(field, raw, None) {
            Ok(value) => value,
            Err(refused) => return refused,
        };
        if let Some(value) = checked {
            if field == "taxpayer_type" {
                effective_type = value.as_str().map(str::to_owned);
            }
            // A branch row keeps its deliberate blank once the server carries
            // buwiz-com#127; the head office's empty string and every empty
            // string before it are absent, never a stored value.
            let empty_branch_fact = matches!(
                field,
                "registered_address" | "zip_code" | "rdo_code" | "phone" | "email"
            ) && value.as_str().is_some_and(str::is_empty);
            let head_row = crate::tax_profile::is_head_office_code(&claim.branch);
            if empty_branch_fact && (head_row || state.options.strip_empty_branch_facts) {
                continue;
            }
            fields.insert(field.to_owned(), value);
        }
    }
    if let Some(raw) = incoming.get("birth_date") {
        match validate_details_field("birth_date", raw, effective_type.as_deref()) {
            Ok(Some(value)) => {
                fields.insert("birth_date".to_owned(), value);
            }
            Ok(None) => {}
            Err(refused) => return refused,
        }
    }
    // Store: the write replaces everything but the names, which live on the row.
    let written = DetailsRow {
        version: stored.version + 1,
        updated_at: Some(unix_now()),
        fields,
        writer_session: session,
    };
    state.details.insert(id.to_owned(), written.clone());
    state.claims[index].registered_name = new_registered;
    state.claims[index].trade_name = new_trade;
    let claim = &state.claims[index];
    json_response(
        200,
        json!({
            "version": written.version,
            "updated_at": written.updated_at,
            "details": details_carrier(claim, Some(&written)),
        }),
    )
}

/// The reading account's email from its user id.
fn email_of(state: &State, account: &str) -> Option<String> {
    state
        .users
        .values()
        .find(|user| user.id == account)
        .map(|user| user.email.clone())
}

/// Whether `TIN_MAIL` lets this reading account see any Buwiz address.
fn tin_mail_sees(state: &State, reader_email: &str) -> bool {
    match state.options.tin_mail {
        TinMail::Off | TinMail::Test => false,
        TinMail::On => true,
        TinMail::Staff => state
            .options
            .staff
            .iter()
            .any(|staff| staff.eq_ignore_ascii_case(reader_email)),
    }
}

/// The row's `confirmation_email`, by the rule the protocol finalises:
/// `<root>@buwiz.com` when the row reads approved on its own review (paused
/// or not), or through a live file grant while the owner's row is approved
/// and not paused; never on a test TIN; `TIN_MAIL` is judged for the reading
/// account. Every other row carries none.
fn confirmation_email(
    state: &State,
    reader_email: &str,
    root: &str,
    approved: bool,
) -> Option<Value> {
    if !approved || TEST_ROOTS.contains(&root) || !tin_mail_sees(state, reader_email) {
        return None;
    }
    Some(json!(format!("{root}@buwiz.com")))
}

/// The copy state the mock puts on an eligible own row. Only masked hints are
/// ever answered. The waiting row's time is one day after the 24 hours started
/// and stable from then on: repeated reads answer the same `effective_at`, as
/// the real account does, so a re-read is not a spurious change.
/// The mock's waiting copy takes effect at this fixed instant, never at a
/// reading of the clock: every answer in every run carries the same
/// `effective_at`, so a re-read is never a spurious change and a test can
/// assert the waiting sentence exactly. (2033-05-18T03:33:20Z.)
pub const COPY_WAITING_EFFECTIVE_AT: i64 = 2_000_000_000;

impl State {
    /// The waiting copy's effective time is the fixed constant whenever the
    /// setting is waiting.
    fn ensure_copy_clock(&mut self) {
        if matches!(self.options.copy, ConfirmationCopy::Waiting) {
            self.copy_effective_at = Some(COPY_WAITING_EFFECTIVE_AT);
        }
    }
}

fn copy_value(state: &State) -> Value {
    match state.options.copy {
        ConfirmationCopy::Off => json!({"state": "off"}),
        ConfirmationCopy::On => json!({"state": "on", "hint": "r***@example.com"}),
        ConfirmationCopy::Waiting => {
            let effective_at = state.copy_effective_at.unwrap_or(COPY_WAITING_EFFECTIVE_AT);
            json!({
                "state": "waiting",
                "hint": "n***@example.com",
                "effective_at": effective_at,
                "current_hint": if state.copy_waiting_current {
                    json!("r***@example.com")
                } else {
                    Value::Null
                }
            })
        }
    }
}

/// `GET /api/tax-profiles`. `include=all` (also `all,pending`, as shipped apps ask): every live claim with `next`,
/// those that send first, then paused ones, then the rest, oldest first, with `"include":"all"`. `include=pending`:
/// the ones that send, then the open ones, each with `status`. No include: the ones that send. Every mode counts
/// toward one limit per sign-in ([`MockOptions::tax_profile_reads`] in 10 minutes).
fn tax_profiles(r: &Request, state: &mut State, query: &HashMap<String, String>) -> Response {
    let (session, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if state.profile_read_failures > 0 {
        state.profile_read_failures -= 1;
        return api_error(
            503,
            "busy",
            "The account server is busy. Try again in a moment.",
        );
    }
    let limit = state.options.tax_profile_reads;
    if let Some(refused) = per_sign_in(
        &mut state.profile_reads,
        &session,
        limit,
        PROFILE_READS_WINDOW,
    ) {
        return refused;
    }
    let full = scope == SCOPE_APP;
    let origin = account_origin(r, state);
    state.ensure_copy_clock();
    let include: Vec<&str> = query
        .get("include")
        .map(|include| include.split(',').map(str::trim).collect())
        .unwrap_or_default();
    let mine: Vec<&Claim> = state
        .claims
        .iter()
        .filter(|claim| claim.account == account)
        .collect();
    let group = |claim: &&Claim| match claim.state {
        TinState::Approved => 0,
        TinState::Paused => 1,
        _ => 2,
    };
    if include.contains(&"all") {
        let with_details = include.contains(&"details");
        let mut listed = mine;
        listed.sort_by_key(group);
        let reader_email = email_of(state, &account).unwrap_or_default();
        let copy_json = copy_value(state);
        let mut profiles: Vec<Value> = listed
            .into_iter()
            .map(|claim| {
                let owned_elsewhere = !matches!(claim.state, TinState::Approved | TinState::Paused)
                    && state.claims.iter().any(|other| {
                        other.account != claim.account
                            && other.root == claim.root
                            && other.branch == claim.branch
                            && matches!(other.state, TinState::Approved | TinState::Paused)
                    });
                let sharing = sharing_row(state, claim);
                // The row carries the TIN root's Buwiz address while it reads
                // approved: its own approved row, paused or not, or a live file
                // grant while the owner's row is approved (listed_row's file
                // standing). A view grant or a test TIN never carries it.
                let own_approved = matches!(claim.state, TinState::Approved | TinState::Paused);
                let file_grant = sharing.shared.as_ref().is_some_and(|share| {
                    share.role == "file" && matches!(sharing.owner_state, Some(TinState::Approved))
                });
                let shared_in = sharing.shared.is_some();
                let mut row = listed_row(
                    claim,
                    full,
                    &origin,
                    owned_elsewhere,
                    with_details,
                    state.details.get(&claim.id),
                    sharing,
                );
                if full
                    && let Some(address) = confirmation_email(
                        state,
                        &reader_email,
                        &claim.root,
                        own_approved || file_grant,
                    )
                {
                    row["confirmation_email"] = address;
                    if own_approved && !shared_in {
                        row["copy"] = copy_json.clone();
                    }
                }
                row
            })
            .collect();
        return json_response(200, json!({"include": "all", "profiles": profiles}));
    }
    let older = |claim: &Claim, status: Option<&str>| {
        let mut row = json!({
            "id": claim.id,
            "tin_masked": format!("***-***-{}-{}", &claim.root[6..], claim.branch),
            "registered_name": claim.registered_name,
            "activated_at": claim.activated_at,
            "permissions": if full { &PROFILE_PERMISSIONS[..] } else { &VIEW_PERMISSIONS[..] },
        });
        if full {
            row["tin"] = json!(dashed_tin(&claim.root, &claim.branch));
        }
        if let Some(status) = status {
            row["status"] = json!(status);
        }
        if TEST_ROOTS.contains(&claim.root.as_str()) {
            row["test_only"] = json!(true);
        }
        row
    };
    let pending = include.contains(&"pending");
    let mut profiles: Vec<Value> = mine
        .iter()
        .filter(|claim| claim.state == TinState::Approved)
        .map(|claim| older(claim, pending.then_some("approved")))
        .collect();
    if pending {
        profiles.extend(mine.iter().filter_map(|claim| {
            let status = match claim.state {
                TinState::Pending => "pending",
                TinState::NeedsFix { .. } => "needs_fix",
                TinState::Unverified => "unverified",
                _ => return None,
            };
            Some(older(claim, Some(status)))
        }));
    }
    json_response(200, json!({"profiles": profiles}))
}

/// `POST /api/tax-profiles`, the server's checks in its order: the BIR app's token only (`403 insufficient_scope`),
/// then the per-sign-in limit (`429 rate_limited`), the JSON and its `kind` (`bad_request`), the TIN (`bad_tin`), a test
/// root (`test_tin`), the names (`name_missing` for an empty registered name, `name_too_long` past 200 bytes), what this
/// account already holds (`409 tin_already_active`, `tin_already_added`, `claim_already_pending`) and the cap of
/// unverified TINs (`409 too_many_unverified`). Then the row is saved as not verified, or approved when the test-only
/// approve-added-TINs option is on unless another account already holds it approved or paused: `201 {"profile": row}`.
fn add_tax_profile(r: &Request, state: &mut State) -> Response {
    state.profile_posts += 1;
    let (session, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        );
    }
    let limit = state.options.tax_profile_adds;
    if let Some(refused) = per_sign_in(
        &mut state.profile_adds,
        &session,
        limit,
        PROFILE_ADDS_WINDOW,
    ) {
        return refused;
    }
    let bad = || {
        api_error(
            400,
            "bad_request",
            "Send a JSON object with kind, tin and registered_name.",
        )
    };
    let Ok(Value::Object(add)) = serde_json::from_slice::<Value>(&r.body) else {
        return bad();
    };
    let text = |key: &str| match add.get(key) {
        Some(Value::String(text)) => Some(Some(text.as_str())),
        None | Some(Value::Null) => Some(None),
        Some(_) => None,
    };
    let (Some(Some(kind)), Some(Some(tin)), Some(Some(registered_name)), Some(trade_name)) = (
        text("kind"),
        text("tin"),
        text("registered_name"),
        text("trade_name"),
    ) else {
        return bad();
    };
    if !matches!(kind, "personal" | "business") {
        return api_error(
            400,
            "bad_request",
            "Choose whether this is a personal or a business TIN.",
        );
    }
    let Some((root, branch)) = parse_combined_tin(tin) else {
        return api_error(400, "bad_tin", "The TIN must have 9 digits.");
    };
    if TEST_ROOTS.contains(&root.as_str()) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    let registered_name = registered_name.trim();
    let trade_name = trade_name.unwrap_or_default().trim();
    if registered_name.is_empty() {
        return api_error(
            400,
            "name_missing",
            "Enter the registered name exactly as it appears on your document.",
        );
    }
    if registered_name.len() > MAX_NAME_BYTES || trade_name.len() > MAX_NAME_BYTES {
        return api_error(
            400,
            "name_too_long",
            "The registered name and the trade name can each be 200 bytes at most.",
        );
    }
    let held = state
        .claims
        .iter()
        .find(|claim| claim.account == account && claim.root == root && claim.branch == branch);
    match held.map(|claim| &claim.state) {
        Some(TinState::Approved | TinState::Paused) => {
            return api_error(
                409,
                "tin_already_active",
                "This TIN is already active on your account.",
            );
        }
        Some(TinState::Unverified) => {
            return api_error(
                409,
                "tin_already_added",
                "This TIN is already on My TINs. Verify it there to send returns.",
            );
        }
        Some(_) => {
            return api_error(
                409,
                "claim_already_pending",
                "You already have a claim for this TIN waiting for review.",
            );
        }
        None => {}
    }
    let waiting = state
        .claims
        .iter()
        .filter(|claim| claim.account == account && claim.state == TinState::Unverified)
        .count();
    if waiting >= MAX_UNVERIFIED {
        return api_error(
            409,
            "too_many_unverified",
            &format!(
                "You have {MAX_UNVERIFIED} TINs waiting to be verified. Verify or remove some first."
            ),
        );
    }
    let active_elsewhere = state.claims.iter().any(|claim| {
        claim.account != account
            && claim.root == root
            && claim.branch == branch
            && matches!(claim.state, TinState::Approved | TinState::Paused)
    });
    let approved = state.options.approve_added_tins && !active_elsewhere;
    let claim = Claim {
        // Deterministic in the loopback mock only, so an end-to-end proof can
        // name the row it just made without another test-only read seam.
        id: format!("profile-{root}-{branch}"),
        account,
        kind: kind.to_owned(),
        root,
        branch,
        registered_name: registered_name.to_owned(),
        trade_name: trade_name.to_owned(),
        state: if approved {
            TinState::Approved
        } else {
            TinState::Unverified
        },
        activated_at: approved.then(unix_now),
        documents: Vec::new(),
        fix_changed: false,
    };
    let origin = account_origin(r, state);
    let profile = listed_row(
        &claim,
        true,
        &origin,
        false,
        false,
        None,
        SharingRow::default(),
    );
    state.claims.push(claim);
    json_response(201, json!({"profile": profile}))
}

/// `GET /api/invites`. This loopback mock has no sharing invitations yet;
/// the important contract is that practice accounts are refused exactly as
/// the server does, so the app can show that refusal as an empty list.
fn my_invites(r: &Request, state: &mut State) -> Response {
    let (_, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        );
    }
    if account_is_practice(state, &account) {
        return api_error(
            403,
            "account_practice",
            "This is a practice account: Buwiz never shares its papers.",
        );
    }
    let rows = state.invite_rows.get(&account).cloned().unwrap_or_default();
    json_response(200, json!({"invites": rows}))
}

// ---------- sharing: Ask to file and the owner's answers ----------

fn sharing_rate_limited(seconds: u64) -> Response {
    let minutes = seconds.max(1).div_ceil(60);
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    let mut refused = api_error(
        429,
        "rate_limited",
        &format!("Too many requests. Try again in {minutes} {unit}."),
    );
    refused
        .headers
        .push(("retry-after", seconds.max(1).to_string()));
    refused.headers.push(("cache-control", "no-store".into()));
    refused
}

fn expire_access_asks(state: &mut State) {
    let cutoff = unix_now() - 30 * 86_400;
    for ask in &mut state.asks {
        if ask.state == "open" && ask.asked_at <= cutoff {
            ask.state = "expired".into();
        }
    }
}

fn requester_email(state: &State, account: &str) -> String {
    state
        .users
        .values()
        .find(|user| user.id == account)
        .map(|user| user.email.clone())
        .unwrap_or_default()
}

fn access_request_json(state: &State, ask: &AccessAsk) -> Value {
    json!({
        "id": ask.id,
        "requester_email": requester_email(state, &ask.asker_account),
        "tax_profile_id": ask.asker_profile_id,
        "tin_masked": format!("***-***-{}-{}", &ask.root[6..], ask.branch),
        "state": ask.state,
        "asked_at": ask.asked_at,
        "answered_at": ask.answered_at,
    })
}

fn latest_ask<'a>(
    state: &'a State,
    asker_account: &str,
    root: &str,
    branch: &str,
) -> Option<&'a AccessAsk> {
    state
        .asks
        .iter()
        .rev()
        .find(|ask| ask.asker_account == asker_account && ask.root == root && ask.branch == branch)
}

fn live_share<'a>(
    state: &'a State,
    grantee_account: &str,
    root: &str,
    branch: &str,
) -> Option<&'a ShareGrant> {
    state.shares.iter().find(|share| {
        share.grantee_account == grantee_account && share.root == root && share.branch == branch
    })
}

fn new_access_ask(
    state: &mut State,
    owner_account: &str,
    asker_account: &str,
    asker_profile_id: &str,
    tin: (&str, &str),
    ask_state: &str,
    answered_at: Option<i64>,
) -> AccessAsk {
    let (root, branch) = tin;
    if let Some(ask) = state
        .asks
        .iter_mut()
        .find(|ask| ask.asker_account == asker_account && ask.root == root && ask.branch == branch)
    {
        ask.owner_account = owner_account.to_owned();
        ask.asker_profile_id = asker_profile_id.to_owned();
        ask.state = ask_state.to_owned();
        ask.answered_at = answered_at;
        if ask_state == "open" {
            ask.asked_at = unix_now();
        }
        return ask.clone();
    }
    state.ask_ids += 1;
    let ask = AccessAsk {
        id: format!("ask-{}", state.ask_ids),
        owner_account: owner_account.to_owned(),
        asker_account: asker_account.to_owned(),
        asker_profile_id: asker_profile_id.to_owned(),
        root: root.to_owned(),
        branch: branch.to_owned(),
        state: ask_state.to_owned(),
        asked_at: unix_now(),
        answered_at,
    };
    state.asks.push(ask.clone());
    ask
}

/// The seed shares of the loopback fixture (`--share` or `add_share`), in the
/// ask-grant model's own terms: the owner account's row is the one the seed
/// TIN made, the grantee gets its unverified claim as a real grant would leave
/// it, and the live share links them.
fn seed_share(state: &mut State, owner: &str, root: &str, branch: &str, role: &str, grantee: &str) {
    let root = root
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>();
    let owner_account = user(state, &owner.to_ascii_lowercase()).id;
    let (grantee_account, _) = ensure_unverified_claim(state, grantee, &root, branch);
    new_share(state, &owner_account, &grantee_account, &root, branch, role);
}

fn new_share(
    state: &mut State,
    owner_account: &str,
    grantee_account: &str,
    root: &str,
    branch: &str,
    role: &str,
) -> ShareGrant {
    if let Some(share) = state.shares.iter_mut().find(|share| {
        share.grantee_account == grantee_account && share.root == root && share.branch == branch
    }) {
        share.owner_account = owner_account.to_owned();
        share.role = role.to_owned();
        share.since = unix_now();
        return share.clone();
    }
    state.share_ids += 1;
    let share = ShareGrant {
        id: format!("share-{}", state.share_ids),
        owner_account: owner_account.to_owned(),
        grantee_account: grantee_account.to_owned(),
        root: root.to_owned(),
        branch: branch.to_owned(),
        role: role.to_owned(),
        since: unix_now(),
        mail_since: None,
    };
    state.shares.push(share.clone());
    share
}

/// `POST /api/tax-profiles/{id}/access-request`.
fn create_access_request(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, account, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if account_is_practice(state, &account) {
        return api_error(
            403,
            "account_practice",
            "This is a practice account: Buwiz never shares its papers.",
        );
    }
    if profile_is_test(&state.claims[index]) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    expire_access_asks(state);
    let claim = state.claims[index].clone();
    let Some(owner) = state
        .claims
        .iter()
        .find(|owner| {
            owner.account != account
                && owner.root == claim.root
                && owner.branch == claim.branch
                && matches!(owner.state, TinState::Approved | TinState::Paused)
        })
        .cloned()
    else {
        return api_error(
            404,
            "tin_not_owned_elsewhere",
            "No other account has verified this TIN.",
        );
    };
    if state
        .limited_shares
        .contains(&(account.clone(), claim.root.clone(), claim.branch.clone()))
    {
        return sharing_rate_limited(720);
    }
    let limit = state.options.access_request_asks;
    if let Some(mut refused) = per_sign_in(
        &mut state.ask_writes,
        &session,
        limit,
        ACCESS_REQUEST_ASKS_WINDOW,
    ) {
        refused.headers.push(("cache-control", "no-store".into()));
        return refused;
    }
    let owner_waiting = state
        .asks
        .iter()
        .filter(|ask| {
            ask.owner_account == owner.account
                && ask.root == claim.root
                && ask.branch == claim.branch
                && ask.state == "open"
        })
        .count();
    if owner_waiting >= MAX_OPEN_ASKS_PER_ROW {
        return sharing_rate_limited(86_400);
    }
    let waiting = state
        .asks
        .iter()
        .filter(|ask| ask.asker_account == account && ask.state == "open")
        .count();
    if waiting >= MAX_OPEN_ASKS_PER_ASKER {
        return api_error(
            409,
            "too_many_requests",
            "You have 20 requests waiting. Wait for an answer first.",
        );
    }
    if let Some(ask) = latest_ask(state, &account, &claim.root, &claim.branch) {
        if ask.state == "open" {
            return api_error(
                409,
                "request_already_open",
                "A request for this TIN is already open.",
            );
        }
        if ask.state == "declined"
            && ask
                .answered_at
                .is_some_and(|answered| unix_now() - answered < 7 * 86_400)
        {
            return api_error(
                409,
                "request_too_soon",
                "You can ask again 7 days after a decline.",
            );
        }
    }
    if live_share(state, &account, &claim.root, &claim.branch).is_some() {
        return api_error(
            409,
            "share_exists",
            "This TIN is already shared with your account.",
        );
    }
    let ask = new_access_ask(
        state,
        &owner.account,
        &account,
        &claim.id,
        (&claim.root, &claim.branch),
        "open",
        None,
    );
    json_response(201, json!({"request": access_request_json(state, &ask)}))
}

/// `GET /api/access-requests`: the caller's owner rows' open asks, oldest first.
fn my_access_requests(r: &Request, state: &mut State) -> Response {
    let (_, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        );
    }
    expire_access_asks(state);
    let rows: Vec<Value> = state
        .asks
        .iter()
        .filter(|ask| ask.owner_account == account && ask.state == "open")
        .map(|ask| access_request_json(state, ask))
        .collect();
    json_response(200, json!({"requests": rows}))
}

/// `POST /api/access-requests/{id}/answer` with `decline`, `view` or `file`.
fn answer_access_request(r: &Request, state: &mut State, id: &str) -> Response {
    let (_, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        );
    }
    if account_is_practice(state, &account) {
        return api_error(
            403,
            "account_practice",
            "This is a practice account: Buwiz never shares its papers.",
        );
    }
    expire_access_asks(state);
    let Some(index) = state
        .asks
        .iter()
        .position(|ask| ask.id == id && ask.owner_account == account)
    else {
        return api_error(404, "not_found", "This request was not found.");
    };
    if TEST_ROOTS.contains(&state.asks[index].root.as_str()) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    if state.asks[index].state == "expired" {
        return api_error(409, "request_expired", "This request has expired.");
    }
    if state.asks[index].state != "open" {
        return api_error(
            409,
            "request_already_answered",
            "This request was already answered.",
        );
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let answer = body
        .get("answer")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !matches!(answer, "decline" | "view" | "file") {
        return api_error(400, "bad_request", "Send answer as decline, view or file.");
    }
    if matches!(answer, "view" | "file") {
        let ask = &state.asks[index];
        if live_share(state, &ask.asker_account, &ask.root, &ask.branch).is_some() {
            return api_error(
                409,
                "share_exists",
                "This TIN is already shared with that account.",
            );
        }
        let shares = state
            .shares
            .iter()
            .filter(|share| {
                share.owner_account == account
                    && share.root == ask.root
                    && share.branch == ask.branch
            })
            .count();
        if shares >= MAX_SHARES_PER_ROW {
            return api_error(
                409,
                "too_many_shares",
                "This TIN is shared with 20 accounts. Remove one first.",
            );
        }
    }
    let mut ask = state.asks[index].clone();
    ask.state = if answer == "decline" {
        "declined".to_owned()
    } else {
        answer.to_owned()
    };
    ask.answered_at = Some(unix_now());
    state.asks[index] = ask.clone();
    if matches!(answer, "view" | "file") {
        new_share(
            state,
            &account,
            &ask.asker_account,
            &ask.root,
            &ask.branch,
            answer,
        );
    }
    json_response(200, json!({"request": access_request_json(state, &ask)}))
}

fn ensure_unverified_claim(
    state: &mut State,
    email: &str,
    root: &str,
    branch: &str,
) -> (String, String) {
    let account = user(state, &email.to_ascii_lowercase()).id;
    if let Some(claim) = state
        .claims
        .iter()
        .find(|claim| claim.account == account && claim.root == root && claim.branch == branch)
    {
        return (account, claim.id.clone());
    }
    let id = format!("profile-{root}-{branch}");
    state.claims.push(Claim {
        id: id.clone(),
        account: account.clone(),
        kind: "personal".into(),
        root: root.to_owned(),
        branch: branch.to_owned(),
        registered_name: "SHARED TIN".into(),
        trade_name: String::new(),
        state: TinState::Unverified,
        activated_at: None,
        documents: Vec::new(),
        fix_changed: false,
    });
    (account, id)
}

/// `POST /api/test/sharing`: loopback-only control of one TIN's sharing state.
/// `{tin, act:"state", value}` puts the caller's row into none, asked,
/// declined, view, full, held, ended or limited. `{tin, act:"ask", value}`
/// makes `value` (an email) ask the caller for that TIN. `{tin, act:"mail",
/// value}` lends the caller the mail of a TIN shared with it (`on`), or takes
/// that back (`off`).
fn test_sharing(r: &Request, state: &mut State) -> Response {
    let (_, account, scope) = match api_bearer(r, state) {
        Ok(grant) => grant,
        Err(refused) => return refused,
    };
    if scope != SCOPE_APP {
        return api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        );
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let get = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or_default();
    let Some((root, branch)) = parse_combined_tin(get("tin")) else {
        return api_error(400, "bad_tin", "The TIN must have 9 digits.");
    };
    let Some(index) = state
        .claims
        .iter()
        .position(|claim| claim.account == account && claim.root == root && claim.branch == branch)
    else {
        return api_error(404, "not_found", "No such tax profile.");
    };
    let caller = state.claims[index].clone();
    match (get("act"), get("value")) {
        ("ask", email) if !email.is_empty() => {
            let (asker_account, asker_profile) =
                ensure_unverified_claim(state, email, &root, &branch);
            new_access_ask(
                state,
                &account,
                &asker_account,
                &asker_profile,
                (&root, &branch),
                "open",
                None,
            );
            json_response(200, json!({"ok": true}))
        }
        ("mail", lent @ ("on" | "off")) => {
            let since = (lent == "on").then(unix_now);
            if mail::lend(state, &account, &root, &branch, since) {
                json_response(200, json!({"ok": true}))
            } else {
                api_error(404, "not_found", "Nobody shares this TIN with the account.")
            }
        }
        ("state", wanted) => {
            if !matches!(
                wanted,
                "none" | "asked" | "declined" | "view" | "full" | "held" | "ended" | "limited"
            ) {
                return api_error(400, "bad_request", "Unknown sharing state.");
            }
            state.shares.retain(|share| {
                !(share.grantee_account == account && share.root == root && share.branch == branch)
            });
            state
                .limited_shares
                .remove(&(account.clone(), root.clone(), branch.clone()));
            if wanted == "limited" {
                state.asks.retain(|ask| {
                    !(ask.asker_account == account && ask.root == root && ask.branch == branch)
                });
                state
                    .limited_shares
                    .insert((account.clone(), root.clone(), branch.clone()));
                return json_response(200, json!({"ok": true}));
            }
            if wanted == "none" {
                state.asks.retain(|ask| {
                    !(ask.asker_account == account && ask.root == root && ask.branch == branch)
                });
                return json_response(200, json!({"ok": true}));
            }
            let owner_index = state.claims.iter().position(|owner| {
                owner.account != account
                    && owner.root == root
                    && owner.branch == branch
                    && matches!(owner.state, TinState::Approved | TinState::Paused)
            });
            let Some(owner_index) = owner_index else {
                return api_error(
                    404,
                    "tin_not_owned_elsewhere",
                    "No other account has verified this TIN.",
                );
            };
            let owner_account = state.claims[owner_index].account.clone();
            let (ask_state, role) = match wanted {
                "asked" => ("open", None),
                "declined" => ("declined", None),
                "view" => ("view", Some("view")),
                "full" | "held" | "ended" => ("file", Some("file")),
                _ => unreachable!(),
            };
            let answered_at = (ask_state != "open").then(unix_now);
            new_access_ask(
                state,
                &owner_account,
                &account,
                &caller.id,
                (&root, &branch),
                ask_state,
                answered_at,
            );
            if wanted == "held" {
                state.claims[owner_index].state = TinState::Paused;
            } else if matches!(state.claims[owner_index].state, TinState::Paused) {
                state.claims[owner_index].state = TinState::Approved;
                state.claims[owner_index].activated_at = Some(unix_now());
            }
            if let Some(role) = role.filter(|_| wanted != "ended") {
                new_share(state, &owner_account, &account, &root, &branch, role);
            }
            json_response(200, json!({"ok": true}))
        }
        _ => api_error(
            400,
            "bad_request",
            "Send act as state, ask or mail with a value.",
        ),
    }
}

// ---------- S1 verification papers, send-for-review and hand-off ----------

fn account_is_practice(state: &State, account: &str) -> bool {
    state
        .users
        .values()
        .any(|u| u.id == account && is_practice(state, &u.email))
}

/// The caller's own live row, or the API's indistinguishable 404. `(session, account, index)`.
fn own_profile(r: &Request, state: &State, id: &str) -> Result<(String, String, usize), Response> {
    let (session, account, scope) = api_bearer(r, state)?;
    if scope != SCOPE_APP {
        return Err(api_error(
            403,
            "insufficient_scope",
            "only the Buwiz BIR app can file returns",
        ));
    }
    let Some(index) = state
        .claims
        .iter()
        .position(|claim| claim.account == account && claim.id == id)
    else {
        return Err(api_error(
            404,
            "not_found",
            "This tax profile was not found.",
        ));
    };
    Ok((session, account, index))
}

fn fix_reason_json(code: &str, sentence: &str) -> Value {
    let label = match code {
        "blurry" => "Blurry photo",
        "name_mismatch" => "Name does not match",
        "wrong_document" => "Wrong document",
        "tin_mismatch" => "TIN does not match",
        "authority_missing" => "Proof of authority missing",
        _ => "Document problem",
    };
    json!({"code":code,"label":label,"message":sentence})
}

fn verification_json(claim: &Claim) -> Value {
    let required: &[&str] = if claim.kind == "personal" {
        &["tin_id", "selfie"]
    } else {
        &["form_2303", "government_id"]
    };
    let documents: Vec<Value> = claim
        .documents
        .iter()
        .map(|document| {
            json!({
                "kind": document.kind,
                "filename": document.filename,
                "content_type": document.content_type,
                "size_bytes": document.size_bytes,
                "sha256": document.sha256,
            })
        })
        .collect();
    let fix = match &claim.state {
        TinState::NeedsFix { reasons, note } => json!({
            "reasons": reasons.iter().map(|(code, sentence)| fix_reason_json(code, sentence)).collect::<Vec<_>>(),
            "note": note,
        }),
        _ => Value::Null,
    };
    json!({
        "required": required,
        "required_if_company": if claim.kind == "business" { json!(["authority"]) } else { json!([]) },
        "documents": documents,
        "fix": fix,
    })
}

fn profile_answer(r: &Request, state: &State, claim: &Claim) -> Value {
    let mut row = listed_row(
        claim,
        true,
        &account_origin(r, state),
        false,
        false,
        None,
        sharing_row(state, claim),
    );
    row["verification"] = verification_json(claim);
    row
}

fn profile_is_open(claim: &Claim) -> bool {
    matches!(
        claim.state,
        TinState::Unverified | TinState::Pending | TinState::NeedsFix { .. }
    )
}

fn profile_is_test(claim: &Claim) -> bool {
    TEST_ROOTS.contains(&claim.root.as_str())
}

fn practice_refusal(state: &State, account: &str) -> Option<Response> {
    account_is_practice(state, account).then(|| {
        api_error(
            403,
            "account_practice",
            "This is a practice account: Buwiz never reviews its papers.",
        )
    })
}

fn document_kinds(kind: &str) -> &'static [&'static str] {
    if kind == "personal" {
        &["tin_id", "selfie", "national_id"]
    } else {
        &["form_2303", "government_id", "authority"]
    }
}

fn required_kinds(kind: &str) -> &'static [&'static str] {
    if kind == "personal" {
        &["tin_id", "selfie"]
    } else {
        &["form_2303", "government_id"]
    }
}

fn sniff_paper(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if matches!(brand, b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1") {
            return Some("image/heic");
        }
    }
    None
}

fn write_limited(state: &mut State, session: &str, which: &str) -> Option<Response> {
    let (calls, limit, window) = match which {
        "write" => (&mut state.profile_writes, 60, Duration::from_secs(3600)),
        "review" => (&mut state.review_posts, 10, Duration::from_secs(3600)),
        "handoff_post" => (&mut state.handoff_posts, 5, Duration::from_secs(3600)),
        _ => (&mut state.handoff_reads, 300, Duration::from_secs(600)),
    };
    per_sign_in(calls, session, limit, window)
}

fn document_json(document: &ClaimDocument) -> Value {
    json!({
        "kind": document.kind,
        "filename": document.filename,
        "content_type": document.content_type,
        "size_bytes": document.size_bytes,
        "sha256": document.sha256,
    })
}

fn get_profile(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, _, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let limit = state.options.tax_profile_reads;
    if let Some(refused) = per_sign_in(
        &mut state.profile_reads,
        &session,
        limit,
        PROFILE_READS_WINDOW,
    ) {
        return refused;
    }
    let claim = state.claims[index].clone();
    json_response(200, json!({"profile": profile_answer(r, state, &claim)}))
}

/// `DELETE /api/tax-profiles/{id}`: the owner's own row goes away with its
/// papers and phone link. The mock has only live states, so the deletable
/// set here is unverified, pending and needs-fix; approved or paused rows
/// answer the server's conflict.
fn delete_profile(r: &Request, state: &mut State, id: &str) -> Response {
    let (_, _, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if !matches!(
        state.claims[index].state,
        TinState::Unverified | TinState::Pending | TinState::NeedsFix { .. }
    ) {
        return api_error(
            409,
            "claim_not_deletable",
            "This TIN cannot be removed while it is active.",
        );
    }
    let handoff_key = (
        state.claims[index].account.clone(),
        state.claims[index].id.clone(),
    );
    state.claims.remove(index);
    state.handoffs.remove(&handoff_key);
    Response {
        status: 204,
        kind: "application/json",
        body: String::new(),
        body_bytes: None,
        headers: vec![],
    }
}

fn put_document(
    r: &Request,
    state: &mut State,
    id: &str,
    kind: &str,
    query: &HashMap<String, String>,
) -> Response {
    let (session, account, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if let Some(refused) = practice_refusal(state, &account) {
        return refused;
    }
    if profile_is_test(&state.claims[index]) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    if !profile_is_open(&state.claims[index]) {
        return api_error(
            409,
            "files_locked",
            "These papers are locked while the row is closed.",
        );
    }
    if let Some(refused) = write_limited(state, &session, "write") {
        return refused;
    }
    let claim_kind = state.claims[index].kind.clone();
    if !document_kinds(&claim_kind).contains(&kind) {
        return api_error(
            400,
            "wrong_documents",
            "This paper does not belong to this kind of TIN.",
        );
    }
    if r.body.len() > 10 * 1024 * 1024 {
        return api_error(
            413,
            "file_too_big",
            "Each photo or PDF can be 10 MB at most.",
        );
    }
    let Some(content_type) = sniff_paper(&r.body) else {
        return api_error(
            400,
            "file_type",
            "Use a clear photo or a PDF of the document.",
        );
    };
    if kind == "selfie" && content_type == "application/pdf" {
        return api_error(400, "file_type", "The selfie must be a photo, not a PDF.");
    }
    let filename = query
        .get("filename")
        .map(String::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(kind)
        .chars()
        .take(160)
        .collect::<String>();
    use sha2::Digest;
    let digest = sha2::Sha256::digest(&r.body);
    let document = ClaimDocument {
        kind: kind.to_owned(),
        filename,
        content_type: content_type.to_owned(),
        size_bytes: r.body.len() as u64,
        sha256: hex::encode(digest),
    };
    let answer = document_json(&document);
    let claim = &mut state.claims[index];
    claim.documents.retain(|held| held.kind != kind);
    claim.documents.push(document);
    claim.fix_changed = true;
    json_response(200, json!({"document": answer}))
}

fn delete_document(r: &Request, state: &mut State, id: &str, kind: &str) -> Response {
    let (session, account, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if let Some(refused) = practice_refusal(state, &account) {
        return refused;
    }
    if profile_is_test(&state.claims[index]) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    if !profile_is_open(&state.claims[index]) {
        return api_error(
            409,
            "files_locked",
            "These papers are locked while the row is closed.",
        );
    }
    if let Some(refused) = write_limited(state, &session, "write") {
        return refused;
    }
    let claim = &mut state.claims[index];
    let claim_kind = claim.kind.clone();
    if !document_kinds(&claim_kind).contains(&kind) {
        return api_error(
            400,
            "wrong_documents",
            "This paper does not belong to this kind of TIN.",
        );
    }
    if matches!(claim.state, TinState::Pending | TinState::NeedsFix { .. })
        && required_kinds(&claim_kind).contains(&kind)
    {
        return api_error(
            409,
            "file_required",
            "This paper is required. Replace it instead of removing it.",
        );
    }
    claim.documents.retain(|held| held.kind != kind);
    claim.fix_changed = true;
    json_response(200, json!({"removed":true}))
}

fn send_profile_for_review(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, account, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if let Some(refused) = practice_refusal(state, &account) {
        return refused;
    }
    if profile_is_test(&state.claims[index]) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    if matches!(state.claims[index].state, TinState::Pending) {
        return api_error(
            409,
            "claim_already_pending",
            "You already have a claim for this TIN waiting for review.",
        );
    }
    if !matches!(
        state.claims[index].state,
        TinState::Unverified | TinState::NeedsFix { .. }
    ) {
        return api_error(
            409,
            "files_locked",
            "These papers are locked while the row is closed.",
        );
    }
    if let Some(refused) = write_limited(state, &session, "review") {
        return refused;
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let changed_name = body
        .get("registered_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != state.claims[index].registered_name)
        .map(str::to_owned);
    {
        let claim = &state.claims[index];
        for required in required_kinds(&claim.kind) {
            if !claim
                .documents
                .iter()
                .any(|document| document.kind == *required)
            {
                let (code, sentence) = match *required {
                    "tin_id" => ("need_tin_id", "Add a photo or PDF of the TIN ID."),
                    "selfie" => ("need_selfie", "Add a selfie."),
                    "form_2303" => ("need_2303", "Add a photo or PDF of Form 2303."),
                    _ => ("need_id", "Add a photo or PDF of a government ID."),
                };
                return api_error(409, code, sentence);
            }
        }
        if matches!(claim.state, TinState::NeedsFix { .. })
            && !claim.fix_changed
            && changed_name.is_none()
        {
            return api_error(
                409,
                "fix_needs_change",
                "Change a paper or the name before sending it again.",
            );
        }
    }
    let claim = &mut state.claims[index];
    if let Some(name) = changed_name {
        claim.registered_name = name;
    }
    claim.state = TinState::Pending;
    claim.fix_changed = false;
    let claim = claim.clone();
    let answer = profile_answer(r, state, &claim);
    json_response(200, json!({"profile": answer}))
}

fn create_handoff(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, account, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if let Some(refused) = practice_refusal(state, &account) {
        return refused;
    }
    if profile_is_test(&state.claims[index]) {
        return api_error(400, "test_tin", TEST_TIN_REFUSED);
    }
    if !profile_is_open(&state.claims[index]) {
        return api_error(
            409,
            "files_locked",
            "These papers are locked while the row is closed.",
        );
    }
    if let Some(refused) = write_limited(state, &session, "handoff_post") {
        return refused;
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let claim = &state.claims[index];
    let allowed = document_kinds(&claim.kind);
    let mut kinds: Vec<String> = match body.get("kinds").and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        None => required_kinds(&claim.kind)
            .iter()
            .filter(|kind| {
                !claim
                    .documents
                    .iter()
                    .any(|document| document.kind == **kind)
            })
            .map(|kind| (*kind).to_owned())
            .collect(),
    };
    if kinds.is_empty() {
        kinds = required_kinds(&claim.kind)
            .iter()
            .map(|kind| (*kind).to_owned())
            .collect();
    }
    if kinds.iter().any(|kind| !allowed.contains(&kind.as_str())) {
        return api_error(
            400,
            "wrong_documents",
            "This paper does not belong to this kind of TIN.",
        );
    }
    let handoff_token = format!("bwh_{}", token().replace('-', ""));
    let handoff = ClaimHandoff {
        state: "waiting".into(),
        expires_at: unix_now() + 600,
        received: Vec::new(),
        token: handoff_token.clone(),
        kinds,
    };
    state.handoffs.insert(
        (state.claims[index].account.clone(), id.to_owned()),
        handoff,
    );
    let url = format!("{}/handoff/{}", account_origin(r, state), handoff_token);
    json_response(
        201,
        json!({"handoff":{"url":url,"expires_at":unix_now()+600}}),
    )
}

fn get_handoff(r: &Request, state: &mut State, id: &str) -> Response {
    let (session, account, _) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    if let Some(refused) = write_limited(state, &session, "handoff_read") {
        return refused;
    }
    let Some(handoff) = state.handoffs.get_mut(&(account, id.to_owned())) else {
        return api_error(404, "not_found", "This tax profile has no phone link.");
    };
    if handoff.expires_at <= unix_now() && handoff.state != "done" {
        handoff.state = "expired".into();
    }
    json_response(
        200,
        json!({"handoff":{
            "state": handoff.state,
            "expires_at": handoff.expires_at,
            "received": handoff.received,
        }}),
    )
}

/// The unauthenticated phone end of a hand-off. `GET /handoff/{token}`
/// opens the link; `PUT /handoff/{token}/{kind}` is the test phone's raw
/// upload of one paper. It can only add or retake the kinds the link was
/// made for, never read or remove a stored paper.
fn phone_handoff_endpoint(r: &Request, state: &mut State, path: &str) -> Response {
    let parts: Vec<&str> = path.split('/').collect();
    let (token, kind) = match parts.as_slice() {
        ["", "handoff", token] => (*token, None),
        ["", "handoff", token, kind] => (*token, Some(*kind)),
        _ => return oauth(404, "not_found", "no such endpoint"),
    };
    let Some(((account, claim_id), handoff)) = state
        .handoffs
        .iter_mut()
        .find(|(_, handoff)| handoff.token == token)
        .map(|(key, handoff)| (key.clone(), handoff))
    else {
        return html(
            "<h1>This link no longer works.</h1><p>Make a new one on your computer.</p>".into(),
        );
    };
    if handoff.expires_at <= unix_now() && handoff.state != "done" {
        handoff.state = "expired".into();
    }
    if handoff.state == "expired" {
        return html(
            "<h1>This link no longer works.</h1><p>Make a new one on your computer.</p>".into(),
        );
    }
    if r.method == "GET" && kind.is_none() {
        if handoff.state == "waiting" {
            handoff.state = "opened".into();
        }
        let kinds = handoff.kinds.join(", ");
        return html(format!(
            "<h1>Add the papers</h1><p>Kinds for this one-time link: {}</p><p>This development page accepts no stored paper back.</p>",
            escape(&kinds)
        ));
    }
    if r.method != "PUT" || kind.is_none() {
        return oauth(404, "not_found", "no such endpoint");
    }
    let kind = kind.unwrap();
    if !handoff.kinds.iter().any(|allowed| allowed == kind) {
        return api_error(
            400,
            "wrong_documents",
            "This paper does not belong to this kind of TIN.",
        );
    }
    let Some(index) = state
        .claims
        .iter()
        .position(|claim| claim.account == account && claim.id == claim_id)
    else {
        return api_error(404, "not_found", "This tax profile was not found.");
    };
    if !profile_is_open(&state.claims[index]) {
        return api_error(
            409,
            "files_locked",
            "These papers are locked while the row is closed.",
        );
    }
    if r.body.len() > 10 * 1024 * 1024 {
        return api_error(
            413,
            "file_too_big",
            "Each photo or PDF can be 10 MB at most.",
        );
    }
    let Some(content_type) = sniff_paper(&r.body) else {
        return api_error(
            400,
            "file_type",
            "Use a clear photo or a PDF of the document.",
        );
    };
    if kind == "selfie" && content_type == "application/pdf" {
        return api_error(400, "file_type", "The selfie must be a photo, not a PDF.");
    }
    use sha2::Digest;
    let digest = sha2::Sha256::digest(&r.body);
    let document = ClaimDocument {
        kind: kind.to_owned(),
        filename: format!("{kind}"),
        content_type: content_type.to_owned(),
        size_bytes: r.body.len() as u64,
        sha256: hex::encode(digest),
    };
    let claim = &mut state.claims[index];
    claim.documents.retain(|held| held.kind != kind);
    claim.documents.push(document);
    claim.fix_changed = true;
    if let Some(handoff) = state.handoffs.get_mut(&(account, claim_id)) {
        if !handoff.received.iter().any(|received| received == kind) {
            handoff.received.push(kind.to_owned());
        }
        if handoff
            .kinds
            .iter()
            .all(|wanted| handoff.received.contains(wanted))
        {
            handoff.state = "done".into();
        }
    }
    json_response(200, json!({"received":kind}))
}

/// `POST /api/tax-profiles/{id}/test-details` — a test-only seam with no
/// place in the protocol: the fields given replace those details fields on
/// the account exactly as another device's write would leave them, the
/// version moves up one, and no validation, rate limit or bearer rule runs
/// beyond owning the row. Recipes use it to make the account move under a
/// device, the thing only a second device could otherwise do.
fn test_details_write(r: &Request, state: &mut State, id: &str) -> Response {
    // No bearer: the runner seeds another device's details before any sign-in
    // exists. The loopback mock is test-only end to end. The path id is the
    // row id or the TIN in any dashed shape: a recipe knows the TIN it seeded,
    // never the row id the account gave it.
    let wanted: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    let Some(index) = state.claims.iter().position(|claim| {
        let digits = format!("{}{}", claim.root, claim.branch);
        claim.id == id || (!wanted.is_empty() && (digits == wanted || claim.root == wanted))
    }) else {
        return api_error(404, "not_found", "No such tax profile.");
    };
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let Some(fields) = body.get("fields").and_then(Value::as_object).cloned() else {
        return api_error(400, "bad_request", "Send a JSON object with fields.");
    };
    let row_id = state.claims[index].id.clone();
    let mut stored = state.details.get(&row_id).cloned().unwrap_or_default();
    for (key, value) in fields {
        if !DETAILS_FIELDS.contains(&key.as_str()) {
            return api_error(
                400,
                "unknown_field",
                "The details store keeps only the explicit list of fields.",
            );
        }
        if value.is_null() {
            stored.fields.remove(&key);
        } else {
            stored.fields.insert(key, value);
        }
    }
    stored.version += 1;
    stored.updated_at = Some(unix_now());
    state.details.insert(row_id, stored.clone());
    json_response(
        200,
        json!({"version": stored.version, "updated_at": stored.updated_at}),
    )
}

fn test_profile_state(r: &Request, state: &mut State, id: &str) -> Response {
    let (_, _, index) = match own_profile(r, state, id) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let message = body
        .get("message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .unwrap_or("The photo is too blurry to read. Retake it in daylight with the whole document inside the frame.");
    state.claims[index].state = match body.get("state").and_then(Value::as_str) {
        Some("needs_fix") => TinState::NeedsFix {
            reasons: vec![("blurry".into(), message.to_owned())],
            note: Some("Retake the paper, then send it for review again.".into()),
        },
        Some("pending") => TinState::Pending,
        Some("approved") => TinState::Approved,
        _ => TinState::Unverified,
    };
    state.claims[index].fix_changed = false;
    let claim = state.claims[index].clone();
    let answer = profile_answer(r, state, &claim);
    json_response(200, json!({"profile": answer}))
}

/// The per-row paper endpoints, when `/api/tax-profiles/{id}` continues with
/// nothing, `documents/{kind}`, `send-for-review` or `handoff`.
fn tax_profile_endpoint(
    r: &Request,
    state: &mut State,
    path: &str,
    query: &HashMap<String, String>,
) -> Response {
    let Some(rest) = path.strip_prefix("/api/tax-profiles/") else {
        return oauth(404, "not_found", "no such endpoint");
    };
    let parts: Vec<&str> = rest.split('/').collect();
    match (r.method.as_str(), parts.as_slice()) {
        ("GET", [id, "details"]) => tax_profile_details_get(r, state, id),
        ("PUT", [id, "details"]) => tax_profile_details_put(r, state, id),
        ("GET", [id]) => get_profile(r, state, id),
        ("DELETE", [id]) => delete_profile(r, state, id),
        ("PUT", [id, "documents", kind]) => put_document(r, state, id, kind, query),
        ("DELETE", [id, "documents", kind]) => delete_document(r, state, id, kind),
        ("POST", [id, "send-for-review"]) => send_profile_for_review(r, state, id),
        ("POST", [id, "handoff"]) => create_handoff(r, state, id),
        ("GET", [id, "handoff"]) => get_handoff(r, state, id),
        ("POST", [id, "test-state"]) => test_profile_state(r, state, id),
        ("POST", [id, "test-details"]) => test_details_write(r, state, id),
        ("POST", [id, "access-request"]) => create_access_request(r, state, id),
        _ => oauth(404, "not_found", "no such endpoint"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_account::{self as cloud, BlockingHttp, CloudError, Http, HttpRequest};

    fn browser_decision(url: &str, code: &str, decision: &str) {
        let browser = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let page = browser
            .get(format!("{url}/signup?next=%2Fdevice"))
            .send()
            .unwrap()
            .text()
            .unwrap();
        assert!(page.contains(DEFAULT_EMAIL));
        let response = browser
            .post(format!("{url}/login"))
            .form(&[("email", "tester@buwiz.local"), ("next", "/device")])
            .send()
            .unwrap();
        assert_eq!(response.status(), 303);
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let response = browser
            .get(format!("{url}/device?user_code={code}"))
            .header("cookie", &cookie)
            .send()
            .unwrap();
        assert!(response.text().unwrap().contains("Approve this device?"));
        let response = browser
            .post(format!("{url}/device/decision"))
            .header("cookie", &cookie)
            .form(&[("user_code", code), ("decision", decision)])
            .send()
            .unwrap();
        assert_eq!(response.status(), 200);
    }

    fn request(
        http: &mut BlockingHttp,
        url: &str,
        path: &str,
        body: String,
    ) -> cloud::HttpResponse {
        http.exchange(&HttpRequest {
            method: "POST",
            url: format!("{url}{path}"),
            content_type: "application/json",
            bearer: None,
            body,
        })
        .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_client_browser_approval_refresh_and_logout() {
        let server = MockAccount::start("127.0.0.1:0".parse().unwrap(), false)
            .await
            .unwrap();
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let challenge =
                cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).unwrap();
            browser_decision(&url, &challenge.user_code, "approve");
            let tokens =
                cloud::poll_until(&mut http, &challenge, &mut cloud::unix_now, &mut |_| {
                    panic!("already approved")
                })
                .unwrap();
            let (id, email, _) =
                cloud::load_profile(&mut http, &url, &tokens.access_token).unwrap();
            assert_eq!(email.as_deref(), Some("tester@buwiz.local"));
            let next = cloud::refresh_tokens(&mut http, &url, &tokens.refresh_token).unwrap();
            assert_ne!(tokens.refresh_token, next.refresh_token);
            assert!(matches!(
                cloud::refresh_tokens(&mut http, &url, &tokens.refresh_token),
                Err(CloudError::InvalidGrant)
            ));
            assert_eq!(
                cloud::load_profile(&mut http, &url, &next.access_token)
                    .unwrap()
                    .0,
                id
            );
            cloud::revoke_session(
                &mut http,
                &cloud::AccountSecrets {
                    server_url: url.clone(),
                    access_token: next.access_token.clone(),
                    refresh_token: next.refresh_token.clone(),
                    access_expires_at_unix: 0,
                    user_id: id,
                    email,
                    offline: false,
                    practice: false,
                },
            );
            assert!(matches!(
                cloud::load_profile(&mut http, &url, &next.access_token),
                Err(CloudError::InvalidGrant)
            ));
            assert!(matches!(
                cloud::refresh_tokens(&mut http, &url, &next.refresh_token),
                Err(CloudError::InvalidGrant)
            ));
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn state_dir_keeps_accounts_grants_and_devices_across_restarts() {
        let dir = std::env::temp_dir().join(format!("mock-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let options = || MockOptions {
            state_dir: Some(dir.clone()),
            ..MockOptions::default()
        };
        // First life: a browser-approved sign-in, then the server goes away.
        let (first_id, refresh) = {
            let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options())
                .await
                .unwrap();
            let url = server.url();
            tokio::task::spawn_blocking(move || {
                let mut http = BlockingHttp::new();
                let challenge =
                    cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).unwrap();
                browser_decision(&url, &challenge.user_code, "approve");
                let tokens =
                    cloud::poll_until(&mut http, &challenge, &mut cloud::unix_now, &mut |_| {
                        panic!("already approved")
                    })
                    .unwrap();
                let (id, _, _) =
                    cloud::load_profile(&mut http, &url, &tokens.access_token).unwrap();
                (id, tokens.refresh_token)
            })
            .await
            .unwrap()
        };
        assert!(dir.join("state.json").is_file(), "the state is written");
        // Second life: the stored grant still answers, and a new sign-in of
        // the same address is the SAME user — what a migrating app needs.
        let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options())
            .await
            .unwrap();
        let url = server.url();
        let first_id2 = first_id.clone();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let renewed = cloud::refresh_tokens(&mut http, &url, &refresh).unwrap();
            let (id, _, _) = cloud::load_profile(&mut http, &url, &renewed.access_token).unwrap();
            assert_eq!(
                id, first_id2,
                "the persisted grant answers as the same user"
            );
            let challenge =
                cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).unwrap();
            browser_decision(&url, &challenge.user_code, "approve");
            let tokens =
                cloud::poll_until(&mut http, &challenge, &mut cloud::unix_now, &mut |_| {
                    panic!("already approved")
                })
                .unwrap();
            let (again, _, _) = cloud::load_profile(&mut http, &url, &tokens.access_token).unwrap();
            assert_eq!(
                again, first_id2,
                "a later sign-in of the same address is the same user"
            );
        })
        .await
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pending_denial_empty_and_header_fallback() {
        let server = MockAccount::start("127.0.0.1:0".parse().unwrap(), false)
            .await
            .unwrap();
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            assert_eq!(
                request(&mut http, &url, "/auth/device/start", "{}".into()).status,
                401
            );
            let browser = reqwest::blocking::Client::new();
            let response = browser
                .post(format!("{url}/auth/device/start"))
                .send()
                .unwrap();
            assert_eq!(response.status(), 401);
            let response = browser
                .post(format!("{url}/auth/device/start"))
                .header(
                    "x-buwiz-request-body",
                    "eyJjbGllbnRfaWQiOiJidXdpei1kZXNrdG9wIn0=",
                )
                .send()
                .unwrap();
            assert_eq!(response.status(), 200);
            let response = browser
                .post(format!("{url}/auth/device/start"))
                .header("x-buwiz-request-body", "not-base64!")
                .body(r#"{"client_id":"buwiz-desktop"}"#)
                .send()
                .unwrap();
            assert_eq!(response.status(), 200);
            let response = browser
                .post(format!("{url}/auth/device/start"))
                .header("x-buwiz-request-body", "!")
                .send()
                .unwrap();
            assert_eq!(response.status(), 400);
            let challenge =
                cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).unwrap();
            let body = json!({"client_id":"buwiz-desktop","device_code":challenge.device_code})
                .to_string();
            let pending = request(&mut http, &url, "/auth/device/poll", body.clone());
            assert_eq!(pending.status, 400);
            assert_eq!(
                serde_json::from_str::<Value>(&pending.body).unwrap()["error"],
                "authorization_pending"
            );
            browser_decision(&url, &challenge.user_code, "deny");
            let denied = request(&mut http, &url, "/auth/device/poll", body);
            assert_eq!(
                serde_json::from_str::<Value>(&denied.body).unwrap()["error"],
                "access_denied"
            );
            assert!(
                cloud::poll_until(
                    &mut http,
                    &challenge,
                    &mut cloud::unix_now,
                    &mut |_| panic!("denied")
                )
                .is_err()
            );
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn auto_approve() {
        let server = MockAccount::start("127.0.0.1:0".parse().unwrap(), true)
            .await
            .unwrap();
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let challenge =
                cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).unwrap();
            let tokens =
                cloud::poll_until(&mut http, &challenge, &mut cloud::unix_now, &mut |_| {
                    panic!("auto approved")
                })
                .unwrap();
            assert_eq!(
                cloud::load_profile(&mut http, &url, &tokens.access_token)
                    .unwrap()
                    .1
                    .as_deref(),
                Some(DEFAULT_EMAIL)
            );
            let used = request(
                &mut http,
                &url,
                "/auth/device/poll",
                json!({"client_id":"buwiz-desktop","device_code":challenge.device_code})
                    .to_string(),
            );
            assert_eq!(
                serde_json::from_str::<Value>(&used.body).unwrap()["error"],
                "invalid_grant"
            );
        })
        .await
        .unwrap();
    }

    #[test]
    fn return_paths_stay_local() {
        for path in [
            "",
            "https://evil.com",
            "//evil.com",
            "/\\evil.com",
            "/%2F/evil",
            "/%5cevil.com",
            "/\t/evil.com",
            "/\n/evil.com",
            "/%09/evil.com",
            "/%0d%0aLocation:evil",
        ] {
            assert_eq!(safe_next(path), "/device", "{path:?}");
        }
        for path in [
            "/",
            "/device",
            "/device?user_code=ABCD-EFGH",
            "/device?name=Jane%20Doe",
        ] {
            assert_eq!(safe_next(path), path);
        }
    }

    // ------------------------------------------------------------ the email sign-in

    const INSTALL: &str = "install-id-of-this-test-0001";

    fn post(http: &mut BlockingHttp, url: &str, path: &str, body: Value) -> (u16, Value) {
        let answer = request(http, url, path, body.to_string());
        (
            answer.status,
            serde_json::from_str(&answer.body).unwrap_or(Value::Null),
        )
    }

    fn start_body(email: &str, secret: &str) -> Value {
        json!({"client_id":"buwiz-desktop","email":email,"intent":"sign_in","secret_hash":secret_hash(secret),"platform":"macos","install_id":INSTALL})
    }

    async fn mock(options: MockOptions) -> MockAccount {
        MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
            .await
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pin_reset_mails_and_verify_follow_the_server_contract() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        let token = server.app_token("reset@example.test");
        let state = server.state.clone();
        let (started, mailbox_code, verified) = tokio::task::spawn_blocking(move || {
            let bearer = Some(token.clone());
            let mut http = BlockingHttp::new();
            let started = http
                .exchange(&HttpRequest {
                    method: "POST",
                    url: format!("{url}/api/pin-reset/start"),
                    content_type: "application/json",
                    bearer: bearer.clone(),
                    body: "{}".into(),
                })
                .unwrap();
            let answer: Value = serde_json::from_str(&started.body).unwrap();
            let request_id = answer["request_id"].as_str().unwrap().to_owned();
            let mailbox_code = state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pin_reset_requests
                .values()
                .find(|request| request.email == "reset@example.test" && !request.spent)
                .map(|request| request.code.clone());
            let verified = http
                .exchange(&HttpRequest {
                    method: "POST",
                    url: format!("{url}/api/pin-reset/verify"),
                    content_type: "application/json",
                    bearer,
                    body: json!({"request_id":request_id,"code":DEFAULT_CODE}).to_string(),
                })
                .unwrap();
            (started, mailbox_code, verified)
        })
        .await
        .unwrap();
        assert_eq!(started.status, 200);
        assert_eq!(mailbox_code.as_deref(), Some(DEFAULT_CODE));
        assert_eq!(server.pin_reset_code_for("reset@example.test"), None);
        assert_eq!(verified.status, 200);
        let answer: Value = serde_json::from_str(&verified.body).unwrap();
        assert_eq!(answer["verified"], true);
        assert_eq!(
            server.pin_reset_mails(),
            vec![
                (
                    "reset@example.test".into(),
                    "Your eBIRForms PIN reset code".into()
                ),
                (
                    "reset@example.test".into(),
                    "A PIN reset was asked for in eBIRForms".into()
                ),
            ]
        );
    }

    #[test]
    fn the_secret_hash_is_unpadded_base64url_sha256() {
        assert_eq!(
            secret_hash("abc"),
            "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
        );
        assert!(valid_install_id("abcdefghijklmnop"));
        assert!(!valid_install_id("short"));
        assert!(!valid_install_id("has a space in it, sixteen+"));
        assert!(!valid_install_id(&"a".repeat(65)));
        assert!(valid_email("a@b.co"));
        for bad in ["", "a", "a@b", "@b.co", "a@b.", "a b@c.co", "a@b@c.co"] {
            assert!(!valid_email(bad), "{bad}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_contract_s_clients_limit_and_retry_after() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            // The contract's client id and this app's are both served.
            let mut body = start_body("limit@example.test", "s0");
            body["client_id"] = json!("buwiz-ebirforms");
            body.as_object_mut().unwrap().remove("install_id");
            let (status, _) = post(&mut http, &url, "/auth/email/start", body.clone());
            assert_eq!(status, 200);
            // No install id is never held; the per-address limit is 5 codes an hour.
            for _ in 1..PER_ADDRESS_HOURLY {
                assert_eq!(
                    post(&mut http, &url, "/auth/email/start", body.clone()).0,
                    200
                );
            }
            // The sixth: a fixed hour's wait, in the body and the Retry-After header alike.
            let sixth = reqwest::blocking::Client::new()
                .post(format!("{url}/auth/email/start"))
                .header("content-type", "application/json")
                .body(body.to_string())
                .send()
                .unwrap();
            assert_eq!(sixth.status(), 429);
            assert_eq!(sixth.headers()["retry-after"], "3600");
            let refused: Value = sixth.json().unwrap();
            assert_eq!(refused["error"], "too_many_requests");
            assert_eq!(refused["retry_after"], 3600);
            assert!(refused["message"].as_str().is_some_and(|m| !m.is_empty()));
            assert_eq!(
                server.codes_mailed("limit@example.test"),
                PER_ADDRESS_HOURLY
            );
            // A retry_after is also the Retry-After header.
            let raw = failure(
                429,
                "code_already_sent",
                "Wait.",
                json!({"retry_after": 42}),
            )
            .wire();
            let raw = String::from_utf8(raw).unwrap();
            assert!(raw.contains("retry-after: 42\r\n"), "{raw}");
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_code_signs_in_once_and_a_wrong_one_says_the_tries_left() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let (status, started) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("Filer@Example.test", "s1"),
            );
            assert_eq!(status, 200, "{started}");
            assert_eq!(started["expires_in"], 300);
            assert_eq!(started["resend_after"], 300);
            assert_eq!(started["code_length"], 6);
            let id = started["request_id"].as_str().unwrap().to_owned();
            assert_eq!(
                server.code_for("filer@example.test").as_deref(),
                Some(DEFAULT_CODE)
            );
            let verify =
                |code: &str, secret: &str| json!({"request_id":id,"secret":secret,"code":code});
            let (status, wrong) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                verify("000000", "s1"),
            );
            assert_eq!(
                (status, wrong["error"].as_str()),
                (400, Some("invalid_code"))
            );
            assert_eq!(wrong["attempts_left"], 4);
            assert!(wrong["message"].as_str().is_some());
            // The right code with someone else's secret: not this caller's request.
            let (status, other) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                verify(DEFAULT_CODE, "s2"),
            );
            assert_eq!(
                (status, other["error"].as_str()),
                (400, Some("invalid_request"))
            );
            let (status, tokens) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                verify(DEFAULT_CODE, "s1"),
            );
            assert_eq!(status, 200, "{tokens}");
            let access = tokens["access_token"].as_str().unwrap();
            assert!(tokens["refresh_token"].as_str().is_some());
            let (_, email, _) = cloud::load_profile(&mut http, &url, access).unwrap();
            assert_eq!(email.as_deref(), Some("filer@example.test"));
            // Spent: the same code again is a request to start over.
            let (status, spent) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                verify(DEFAULT_CODE, "s1"),
            );
            assert_eq!(
                (status, spent["error"].as_str()),
                (400, Some("invalid_request"))
            );
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_code_from_another_request_is_invalid_code() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let (_, a) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("a@example.test", "secret-a"),
            );
            let (_, b) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("b@example.test", "secret-b"),
            );
            let code_a = server.code_for("a@example.test").unwrap();
            let code_b = server.code_for("b@example.test").unwrap();
            // Each request has its own code: the first is the default, the next counts up.
            assert_eq!((code_a.as_str(), code_b.as_str()), (DEFAULT_CODE, "246811"));
            // Device B types the code of A's mail: B's request, B's secret, A's code.
            let (status, wrong) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":b["request_id"],"secret":"secret-b","code":code_a}),
            );
            assert_eq!(
                (status, wrong["error"].as_str()),
                (400, Some("invalid_code"))
            );
            // A's request without A's secret is no one's.
            let (status, stolen) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":a["request_id"],"secret":"secret-b","code":code_a}),
            );
            assert_eq!(
                (status, stolen["error"].as_str()),
                (400, Some("invalid_request"))
            );
            let (status, _) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":a["request_id"],"secret":"secret-a","code":code_a}),
            );
            assert_eq!(status, 200);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn resend_waits_for_the_expiry_and_the_old_code_and_link_stop() {
        let server = mock(MockOptions {
            code_ttl: Duration::from_secs(1),
            resend_wait: Duration::from_secs(1),
            ..MockOptions::default()
        })
        .await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let (_, started) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("r@example.test", "s"),
            );
            assert_eq!(started["expires_in"], 1);
            let id = started["request_id"].clone();
            let (status, early) = post(
                &mut http,
                &url,
                "/auth/email/resend",
                json!({"request_id":id,"secret":"s"}),
            );
            assert_eq!(
                (status, early["error"].as_str()),
                (429, Some("too_many_requests"))
            );
            assert!(early["retry_after"].as_u64().unwrap() <= 1);
            // The same address again while its code lives: already sent.
            let (status, again) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("r@example.test", "t"),
            );
            assert_eq!(
                (status, again["error"].as_str()),
                (429, Some("code_already_sent"))
            );
            let old_code = server.code_for("r@example.test").unwrap();
            let old_link = server.link_for("r@example.test").unwrap();
            std::thread::sleep(Duration::from_millis(1100));
            let (status, expired) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":id,"secret":"s","code":old_code}),
            );
            assert_eq!(
                (status, expired["error"].as_str()),
                (400, Some("code_expired"))
            );
            let (status, resent) = post(
                &mut http,
                &url,
                "/auth/email/resend",
                json!({"request_id":id,"secret":"s"}),
            );
            assert_eq!(status, 200, "{resent}");
            assert_eq!(resent["request_id"], id);
            let (status, used) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":id,"secret":"s","link_token":old_link}),
            );
            assert_eq!((status, used["error"].as_str()), (400, Some("link_used")));
            let new_code = server.code_for("r@example.test").unwrap();
            assert_ne!(new_code, old_code, "a Resend's code is a new one");
            let (status, stale) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":id,"secret":"s","code":old_code}),
            );
            assert_eq!(
                (status, stale["error"].as_str()),
                (400, Some("invalid_code"))
            );
            let link = server.link_for("r@example.test").unwrap();
            let (status, _) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":id,"secret":"s","link_token":link}),
            );
            assert_eq!(status, 200);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn five_wrong_codes_are_too_many_and_bad_starts_say_why() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let (_, started) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("t@example.test", "s"),
            );
            let id = started["request_id"].clone();
            let mut lefts = Vec::new();
            for _ in 0..5 {
                let (_, answer) = post(
                    &mut http,
                    &url,
                    "/auth/email/verify",
                    json!({"request_id":id,"secret":"s","code":"111111"}),
                );
                lefts.push(answer["attempts_left"].as_u64().map_or_else(
                    || answer["error"].as_str().unwrap().to_owned(),
                    |n| n.to_string(),
                ));
            }
            assert_eq!(lefts, ["4", "3", "2", "1", "too_many_attempts"]);
            let (_, right) = post(
                &mut http,
                &url,
                "/auth/email/verify",
                json!({"request_id":id,"secret":"s","code":DEFAULT_CODE}),
            );
            // The dead code holds nothing back: a new start for the same address and install is accepted at once.
            assert_eq!(
                post(
                    &mut http,
                    &url,
                    "/auth/email/start",
                    start_body("t@example.test", "s9")
                )
                .0,
                200
            );
            assert_eq!(right["error"], "too_many_attempts");

            let (status, bad) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("not-an-address", "s"),
            );
            assert_eq!(
                (status, bad["error"].as_str()),
                (400, Some("invalid_email"))
            );
            let mut body = start_body("u@example.test", "s");
            body["client_id"] = json!("someone-else");
            let (status, bad) = post(&mut http, &url, "/auth/email/start", body);
            assert_eq!(
                (status, bad["error"].as_str()),
                (400, Some("unknown_client"))
            );
            let mut body = start_body("u@example.test", "s");
            body["install_id"] = json!("short");
            let (status, bad) = post(&mut http, &url, "/auth/email/start", body);
            assert_eq!(
                (status, bad["error"].as_str()),
                (400, Some("bad_install_id"))
            );
            // Another install asking for the same address gets its own request; no install id is never held.
            let (status, _) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("t@example.test", "s"),
            );
            assert_eq!(status, 429);
            let mut other = start_body("t@example.test", "s2");
            other["install_id"] = json!("install-id-of-another-0002");
            assert_eq!(post(&mut http, &url, "/auth/email/start", other).0, 200);
            let mut none = start_body("t@example.test", "s3");
            none.as_object_mut().unwrap().remove("install_id");
            none["platform"] = json!("toaster");
            assert_eq!(
                post(&mut http, &url, "/auth/email/start", none).0,
                200,
                "an unknown platform is no error"
            );
            let (status, bad) = post(
                &mut http,
                &url,
                "/auth/email/resend",
                json!({"request_id":"nope","secret":"s"}),
            );
            assert_eq!(
                (status, bad["error"].as_str()),
                (400, Some("invalid_request"))
            );
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_switches_make_codes_wrong_or_expired_ban_or_turn_the_path_off() {
        let cases = [
            (
                MockOptions {
                    wrong_codes: true,
                    ..MockOptions::default()
                },
                400,
                "invalid_code",
            ),
            (
                MockOptions {
                    expired_codes: true,
                    ..MockOptions::default()
                },
                400,
                "code_expired",
            ),
            (
                MockOptions {
                    banned: vec!["x@example.test".into()],
                    ..MockOptions::default()
                },
                403,
                "account_banned",
            ),
        ];
        for (options, status, code) in cases {
            let server = mock(options).await;
            let url = server.url();
            tokio::task::spawn_blocking(move || {
                let mut http = BlockingHttp::new();
                let (_, started) = post(
                    &mut http,
                    &url,
                    "/auth/email/start",
                    start_body("x@example.test", "s"),
                );
                let (got, answer) = post(
                    &mut http,
                    &url,
                    "/auth/email/verify",
                    json!({"request_id":started["request_id"],"secret":"s","code":DEFAULT_CODE}),
                );
                assert_eq!((got, answer["error"].as_str()), (status, Some(code)));
                drop(server);
            })
            .await
            .unwrap();
        }
        let server = mock(MockOptions {
            no_email: true,
            ..MockOptions::default()
        })
        .await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            for path in [
                "/auth/email/start",
                "/auth/email/resend",
                "/auth/email/verify",
            ] {
                let (status, _) = post(&mut http, &url, path, start_body("x@example.test", "s"));
                assert_eq!(status, 404, "{path}");
            }
            // The browser's device flow still works.
            assert!(cloud::start_device(&mut http, &url, cloud::unix_now(), INSTALL).is_ok());
        })
        .await
        .unwrap();
    }

    /// The checks of `/auth/email/verify` in the server's order, one step at a time: each later check is only reached
    /// once the earlier ones pass.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn verify_checks_request_secret_expiry_code_or_link_then_ban() {
        let server = mock(MockOptions {
            code_ttl: Duration::from_secs(1),
            resend_wait: Duration::from_secs(1),
            banned: vec!["banned@example.test".into()],
            ..MockOptions::default()
        })
        .await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let start = |http: &mut BlockingHttp, email: &str| {
                let (status, started) =
                    post(http, &url, "/auth/email/start", start_body(email, "s"));
                assert_eq!(status, 200, "{started}");
                (
                    started["request_id"].clone(),
                    server.code_for(email).unwrap(),
                    server.link_for(email).unwrap(),
                )
            };
            let verify = |http: &mut BlockingHttp, id: &Value, secret: &str, key: &str, v: &str| {
                let mut body = json!({"request_id":id,"secret":secret});
                body[key] = json!(v);
                let (status, answer) = post(http, &url, "/auth/email/verify", body);
                (status, answer["error"].as_str().map(str::to_owned), answer)
            };
            let error = |http: &mut BlockingHttp, id: &Value, secret: &str, key: &str, v: &str| {
                let (status, error, _) = verify(http, id, secret, key, v);
                (status, error.unwrap_or_default())
            };
            let refused = |status: u16, error: &str| (status, error.to_owned());

            // (1) An unknown request.
            let nobody = json!("no-such-request");
            assert_eq!(
                error(&mut http, &nobody, "s", "code", DEFAULT_CODE),
                refused(400, "invalid_request")
            );

            // (4) Before any expiry: no tries left is too_many_attempts even for the right code; a wrong or replaced
            // link is link_used.
            let (worn, worn_code, _) = start(&mut http, "worn@example.test");
            for _ in 0..ATTEMPTS {
                verify(&mut http, &worn, "s", "code", "000000");
            }
            assert_eq!(
                error(&mut http, &worn, "s", "code", &worn_code),
                refused(400, "too_many_attempts")
            );
            let (linked, _, _) = start(&mut http, "link@example.test");
            assert_eq!(
                error(&mut http, &linked, "s", "link_token", "not-the-link"),
                refused(400, "link_used")
            );
            // (5) A banned account: a wrong code is only invalid_code (the ban is not reached) ...
            let (banned, banned_code, _) = start(&mut http, "banned@example.test");
            let (status, wrong, answer) = verify(&mut http, &banned, "s", "code", "000000");
            assert_eq!((status, wrong.as_deref()), (400, Some("invalid_code")));
            assert_eq!(answer["attempts_left"], 4);
            // ... the right one spends the request, then answers account_banned; the request is used up after it.
            assert_eq!(
                error(&mut http, &banned, "s", "code", &banned_code),
                refused(403, "account_banned")
            );
            assert_eq!(
                error(&mut http, &banned, "s", "code", &banned_code),
                refused(400, "invalid_request")
            );
            // (6) The right code signs in; the request is spent (1: used).
            let (good, good_code, _) = start(&mut http, "good@example.test");
            let (status, _, tokens) = verify(&mut http, &good, "s", "code", &good_code);
            assert_eq!(status, 200);
            assert!(tokens["access_token"].as_str().is_some());
            assert_eq!(
                error(&mut http, &good, "s", "code", &good_code),
                refused(400, "invalid_request")
            );

            // (3) Once a request has expired, every try answers code_expired: the right code, a wrong one (no try is
            // spent), a wrong link, and a request whose tries are used up.
            let (late, late_code, late_link) = start(&mut http, "late@example.test");
            std::thread::sleep(Duration::from_millis(1100));
            // (2) The secret is checked before the expiry: another secret is invalid_request.
            assert_eq!(
                error(&mut http, &late, "other", "code", &late_code),
                refused(400, "invalid_request")
            );
            for (key, v) in [
                ("code", late_code.as_str()),
                ("code", "000000"),
                ("link_token", "not-the-link"),
                ("link_token", late_link.as_str()),
            ] {
                assert_eq!(
                    error(&mut http, &late, "s", key, v),
                    refused(400, "code_expired"),
                    "{key} {v}"
                );
            }
            assert_eq!(
                error(&mut http, &worn, "s", "code", &worn_code),
                refused(400, "code_expired")
            );
            // A Resend gives the expired request a new code, and the tries back: the code is reached again.
            let (status, _) = post(
                &mut http,
                &url,
                "/auth/email/resend",
                json!({"request_id":late,"secret":"s"}),
            );
            assert_eq!(status, 200);
            let (_, wrong, _) = verify(&mut http, &late, "s", "code", &late_code);
            assert_eq!(
                wrong.as_deref(),
                Some("invalid_code"),
                "the old code is a wrong try now"
            );
            // The replaced link: link_used.
            assert_eq!(
                error(&mut http, &late, "s", "link_token", &late_link),
                refused(400, "link_used")
            );
            let link = server.link_for("late@example.test").unwrap();
            assert_eq!(verify(&mut http, &late, "s", "link_token", &link).0, 200);
        })
        .await
        .unwrap();
    }

    /// The per-network limits: start and resend together, every call counted (a refused one too); code checks on their
    /// own count. Over the check limit, or while the server is busy, a check spends none of the request's tries, and the
    /// same request takes the right code once the hour has passed (here: the count forgotten) or the server is free.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_network_limits_and_busy_spend_no_try() {
        let server = mock(MockOptions {
            start_per_network: 2,
            verify_per_network: 1,
            ..MockOptions::default()
        })
        .await;
        let url = server.url();
        let state = server.state.clone();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let (status, _) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("not-an-address", "s"),
            );
            assert_eq!(status, 400);
            let (_, started) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("n@example.test", "s"),
            );
            let id = started["request_id"].clone();
            let code = server.code_for("n@example.test").unwrap();
            let raw = reqwest::blocking::Client::new()
                .post(format!("{url}/auth/email/resend"))
                .header("content-type", "application/json")
                .body(json!({"request_id":id,"secret":"s"}).to_string())
                .send()
                .unwrap();
            assert_eq!(raw.status(), 429);
            assert_eq!(raw.headers()["retry-after"], "3600");
            let refused: Value = raw.json().unwrap();
            assert_eq!(
                (refused["error"].as_str(), refused["retry_after"].as_u64()),
                (Some("too_many_requests"), Some(3600))
            );
            let verify = |http: &mut BlockingHttp, code: &str| {
                post(
                    http,
                    &url,
                    "/auth/email/verify",
                    json!({"request_id":id,"secret":"s","code":code}),
                )
            };
            let tries = || {
                state
                    .lock()
                    .unwrap()
                    .email_requests
                    .values()
                    .next()
                    .unwrap()
                    .attempts_left
            };
            assert_eq!(verify(&mut http, "000000").1["attempts_left"], 4);
            let (status, limited) = verify(&mut http, &code);
            assert_eq!(
                (status, limited["error"].as_str()),
                (429, Some("too_many_requests"))
            );
            assert_eq!(limited["retry_after"], 3600);
            assert_eq!(tries(), 4, "the network's limit spends no try");
            state.lock().unwrap().options.busy_verify = true;
            let (status, busy) = verify(&mut http, &code);
            assert_eq!((status, busy["error"].as_str()), (503, Some("busy")));
            assert_eq!(tries(), 4, "busy spends no try");
            // An hour later and the server free: the same request takes its code.
            {
                let mut state = state.lock().unwrap();
                state.options.busy_verify = false;
                state.network_verifies.clear();
            }
            assert_eq!(verify(&mut http, &code).0, 200);
        })
        .await
        .unwrap();
    }

    /// `code_already_sent` holds the same install while its code is unexpired, unspent and has tries left, with the
    /// seconds until it expires; it does not care whether a mail went out.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_same_install_is_held_while_its_code_is_usable() {
        let server = mock(MockOptions {
            code_ttl: Duration::from_secs(2),
            resend_wait: Duration::from_secs(2),
            ..MockOptions::default()
        })
        .await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            assert_eq!(
                post(
                    &mut http,
                    &url,
                    "/auth/email/start",
                    start_body("h@example.test", "a")
                )
                .0,
                200
            );
            let (status, held) = post(
                &mut http,
                &url,
                "/auth/email/start",
                start_body("h@example.test", "b"),
            );
            assert_eq!(
                (status, held["error"].as_str()),
                (429, Some("code_already_sent"))
            );
            assert!(
                (1..=2).contains(&held["retry_after"].as_u64().unwrap()),
                "{held}"
            );
            std::thread::sleep(Duration::from_millis(2100));
            // Expired: no longer held.
            assert_eq!(
                post(
                    &mut http,
                    &url,
                    "/auth/email/start",
                    start_body("h@example.test", "c")
                )
                .0,
                200
            );
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_registers_once_per_sign_in_and_one_row_per_install() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let sign_in = |http: &mut BlockingHttp, secret: &str| {
                let (_, started) = post(
                    http,
                    &url,
                    "/auth/email/start",
                    start_body("one@example.test", secret),
                );
                let code = server.code_for("one@example.test").unwrap();
                let (_, tokens) = post(
                    http,
                    &url,
                    "/auth/email/verify",
                    json!({"request_id":started["request_id"],"secret":secret,"code":code}),
                );
                tokens
            };
            let register =
                |http: &mut BlockingHttp, access: Option<&str>, install: Option<&str>| {
                    let mut body =
                        json!({"public_key":"pk","name":"Buwiz Forms on macos","platform":"macos"});
                    if let Some(install) = install {
                        body["install_id"] = json!(install);
                    }
                    let answer = http
                        .exchange(&HttpRequest {
                            method: "POST",
                            url: format!("{url}/api/devices"),
                            content_type: "application/json",
                            bearer: access.map(str::to_owned),
                            body: body.to_string(),
                        })
                        .unwrap();
                    (
                        answer.status,
                        serde_json::from_str::<Value>(&answer.body).unwrap(),
                    )
                };
            let first = sign_in(&mut http, "one");
            let access = first["access_token"].as_str().unwrap();
            // The sign-in was asked from INSTALL: another install, or none, is a mismatch.
            assert_eq!(
                register(&mut http, Some(access), Some("install-id-of-another-0002")).1["error"],
                "install_mismatch"
            );
            assert_eq!(
                register(&mut http, Some(access), None).1["error"],
                "install_mismatch"
            );
            assert_eq!(
                register(&mut http, Some(access), Some("bad")).1["error"],
                "bad_install_id"
            );
            let (status, made) = register(&mut http, Some(access), Some(INSTALL));
            assert_eq!(status, 200);
            let (status, again) = register(&mut http, Some(access), Some(INSTALL));
            assert_eq!(
                (status, again["error"].as_str()),
                (409, Some("device_registered"))
            );
            // A refresh is the same sign-in.
            let refreshed =
                cloud::refresh_tokens(&mut http, &url, first["refresh_token"].as_str().unwrap())
                    .unwrap();
            assert_eq!(
                register(&mut http, Some(&refreshed.access_token), Some(INSTALL)).0,
                409
            );
            // A new sign-in on the same install updates its row in place: the same id.
            let second = sign_in(&mut http, "two");
            let (status, updated) =
                register(&mut http, second["access_token"].as_str(), Some(INSTALL));
            assert_eq!(status, 200);
            assert_eq!(updated["id"], made["id"]);
            assert_eq!(server.registered_devices(), 1);
            assert_eq!(
                server.registered(INSTALL),
                Some((
                    made["id"].as_str().unwrap().to_owned(),
                    "macos".into(),
                    "Buwiz Forms on macos".into()
                ))
            );
            assert_eq!(register(&mut http, None, Some(INSTALL)).0, 401);
        })
        .await
        .unwrap();
    }

    /// A sign-in that named no install (an older client's browser flow) may not take an install whose device belongs to
    /// another live sign-in of the account: `409 install_in_use`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_sign_in_without_an_install_cannot_take_one_in_use() {
        let server = mock(MockOptions::default()).await;
        let url = server.url();
        tokio::task::spawn_blocking(move || {
            let mut http = BlockingHttp::new();
            let register = |http: &mut BlockingHttp, access: &str| {
                http.exchange(&HttpRequest {
                    method: "POST",
                    url: format!("{url}/api/devices"),
                    content_type: "application/json",
                    bearer: Some(access.to_owned()),
                    body: json!({"public_key":"pk","name":"n","platform":"macos","install_id":INSTALL}).to_string(),
                })
                .unwrap()
            };
            // The browser account is tester@buwiz.local; its email sign-in from INSTALL registers first.
            let (_, started) = post(&mut http, &url, "/auth/email/start", start_body("tester@buwiz.local", "e"));
            let (_, tokens) = post(&mut http, &url, "/auth/email/verify", json!({"request_id":started["request_id"],"secret":"e","code":DEFAULT_CODE}));
            assert_eq!(register(&mut http, tokens["access_token"].as_str().unwrap()).status, 200);
            let started = request(&mut http, &url, "/auth/device/start", json!({"client_id":"buwiz-desktop"}).to_string());
            let started: Value = serde_json::from_str(&started.body).unwrap();
            browser_decision(&url, started["user_code"].as_str().unwrap(), "approve");
            let polled = request(&mut http, &url, "/auth/device/poll", json!({"client_id":"buwiz-desktop","device_code":started["device_code"]}).to_string());
            let polled: Value = serde_json::from_str(&polled.body).unwrap();
            let answer = register(&mut http, polled["access_token"].as_str().unwrap());
            assert_eq!(answer.status, 409);
            assert_eq!(serde_json::from_str::<Value>(&answer.body).unwrap()["error"], "install_in_use");
        })
        .await
        .unwrap();
    }

    /// The switches for what sits in front of a server: a challenge page is "not available right now", the outer
    /// limit's HTML 429 is "too many tries", on all three paths.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn html_and_an_outer_429_reach_the_client_as_their_sentences() {
        use crate::email_sign_in::{EmailError, Intent, new_secret, resend, start, verify};
        for (options, expected) in [
            (
                MockOptions {
                    html: true,
                    ..MockOptions::default()
                },
                EmailError::NotOffered,
            ),
            (
                MockOptions {
                    html_429: true,
                    ..MockOptions::default()
                },
                EmailError::Throttled,
            ),
        ] {
            let server = mock(options).await;
            let url = server.url();
            let expected = expected.clone();
            tokio::task::spawn_blocking(move || {
                let mut http = BlockingHttp::new();
                let secret = new_secret();
                assert_eq!(
                    start(
                        &mut http,
                        &url,
                        "h@example.test",
                        Intent::SignIn,
                        &secret,
                        "macos",
                        INSTALL,
                        None
                    ),
                    Err(expected.clone())
                );
                assert_eq!(
                    resend(&mut http, &url, "r", &secret, None),
                    Err(expected.clone())
                );
                assert_eq!(
                    verify(&mut http, &url, "r", &secret, "246810"),
                    Err(expected)
                );
                drop(server);
            })
            .await
            .unwrap();
        }
    }

    #[test]
    fn a_new_account_carries_the_test_roots_approved() {
        // Test TINs are added by Buwiz, never from the app: every account the mock creates carries both test roots
        // active and test_only (head office), as production accounts do. A real root is never seeded.
        let state: Arc<Mutex<State>> = Arc::new(Mutex::new(State::default()));
        {
            let mut held = state.lock().unwrap_or_else(|e| e.into_inner());
            user(&mut held, "fresh@example.test");
        }
        let held = state.lock().unwrap_or_else(|e| e.into_inner());
        let account = held.users["fresh@example.test"].id.clone();
        let rows: Vec<(&str, &str, &TinState)> = held
            .claims
            .iter()
            .filter(|claim| claim.account == account)
            .map(|claim| (claim.root.as_str(), claim.branch.as_str(), &claim.state))
            .collect();
        assert_eq!(
            rows.len(),
            2,
            "exactly the two test roots, nothing else: {rows:?}"
        );
        for root in TEST_ROOTS {
            let row = rows
                .iter()
                .find(|(r, _, _)| *r == root)
                .expect("the test root is seeded");
            assert!(
                matches!(row.2, TinState::Approved),
                "the test root is active: {row:?}"
            );
            assert_eq!(row.1, "00000", "the head office");
        }
        assert!(
            !rows.iter().any(|(r, _, _)| *r == "123456788"),
            "a real root is never seeded"
        );
    }

    #[test]
    fn expiry_and_safe_browser_inputs() {
        let mut state = State::default();
        state.devices.insert(
            "expired".into(),
            Device {
                install: None,
                code: "ABCD-EFGH".into(),
                expires: Instant::now() - TTL,
                decision: None,
                consumed: false,
            },
        );
        let response = dispatch(
            &Request {
                peer: IpAddr::from([127, 0, 0, 1]),
                method: "POST".into(),
                target: "/auth/device/poll".into(),
                headers: HashMap::new(),
                body: br#"{"client_id":"buwiz-desktop","device_code":"expired"}"#.to_vec(),
            },
            &mut state,
        );
        assert_eq!(
            serde_json::from_str::<Value>(&response.body).unwrap()["error"],
            "expired_token"
        );
        assert_eq!(safe_next("//example.com"), "/device");
        assert_eq!(safe_next("/\\example.com"), "/device");
        assert_eq!(
            safe_next("/device?user_code=ABCD-EFGH"),
            "/device?user_code=ABCD-EFGH"
        );
        assert_eq!(decode_b64("e30="), Some(b"{}".to_vec()));
        assert_eq!(decode_b64("!"), None);
    }

    /// The account's TINs (TRACK-D-CONTRACT.md) through the app's own client, `bir_submit::Submitter`.
    mod tax_profiles {
        use std::sync::Arc;

        use bir_submit::{AddTinError, Next, SubmitConfig, Submitter, TinKey, TinKind, TinsError};

        use super::*;

        const EMAIL: &str = "filer@example.test";

        /// A fixed access token, as the host's sign-in would give it.
        struct Fixed(String);
        impl bir_submit::TokenSource for Fixed {
            fn access_token(
                &self,
                _force_refresh: bool,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<String, bir_submit::ClientError>>
                        + Send
                        + '_,
                >,
            > {
                let token = self.0.clone();
                Box::pin(async move { Ok(token) })
            }
            fn login(&self) -> Option<String> {
                Some(EMAIL.into())
            }
            fn session_ended(&self) {}
        }

        fn client(url: &str, token: &str) -> Submitter {
            Submitter::new(
                SubmitConfig::new(url).unwrap(),
                Box::new(bir_submit::secrets::MemoryStore::default()),
                Arc::new(Fixed(token.to_owned())),
            )
        }

        /// A mock whose rows link to the app's account site, so their links survive `pinned_account_url`.
        async fn server(options: MockOptions) -> MockAccount {
            mock(MockOptions {
                account_origin: Some(bir_submit::tins::account_site()),
                ..options
            })
            .await
        }

        async fn raw(
            method: reqwest::Method,
            url: &str,
            token: &str,
            body: Option<Value>,
        ) -> (u16, Option<String>, Value) {
            let mut request = reqwest::Client::new()
                .request(method, url)
                .bearer_auth(token);
            if let Some(body) = body {
                request = request.json(&body);
            }
            let response = request.send().await.unwrap();
            let retry_after = response
                .headers()
                .get("retry-after")
                .map(|value| value.to_str().unwrap().to_owned());
            (
                response.status().as_u16(),
                retry_after,
                response.json().await.unwrap_or_default(),
            )
        }

        fn key(tin: &str) -> TinKey {
            TinKey::parse(tin).unwrap()
        }

        /// A file share takes the owner row's activation time exactly; when
        /// the owner row has none, the answer is null, not the read's own time.
        #[test]
        fn file_share_without_owner_activation_time_keeps_it_null() {
            let claim = Claim {
                id: "asker-row".into(),
                account: "asker-account".into(),
                kind: "personal".into(),
                root: "000123453".into(),
                branch: "00000".into(),
                registered_name: "SHARED TIN".into(),
                trade_name: String::new(),
                state: TinState::Unverified,
                activated_at: None,
                documents: Vec::new(),
                fix_changed: false,
            };
            let sharing = SharingRow {
                access_request: None,
                shared: Some(ShareGrant {
                    id: "share-1".into(),
                    owner_account: "owner-account".into(),
                    grantee_account: "asker-account".into(),
                    root: "000123453".into(),
                    branch: "00000".into(),
                    role: "file".into(),
                    since: 10,
                    mail_since: None,
                }),
                owner_state: Some(TinState::Approved),
                owner_activated_at: None,
            };
            let row = listed_row(
                &claim,
                true,
                "http://account.test",
                false,
                false,
                None,
                sharing,
            );
            assert!(row["activated_at"].is_null(), "{row}");
        }

        /// One TIN in every state, and two test TINs. Each row's `next` agrees with `action` and `can_send` (the
        /// contract's invariants), on the raw answer and as the client reads it; test TINs read with `test_only`.
        /// Another app's token gets the same `next` and never an action link.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn next_invariants_hold_on_the_mock() {
            let server = server(MockOptions::default()).await;
            let fix = vec![(
                "blurry".to_owned(),
                "A photo is too blurry to read.".to_owned(),
            )];
            for (tin, state) in [
                ("000-123-453-00000", TinState::Approved),
                ("000-123-454-00000", TinState::Paused),
                ("000-123-455-00000", TinState::Unverified),
                ("000-123-456-00000", TinState::Pending),
                (
                    "000-123-457-00000",
                    TinState::NeedsFix {
                        reasons: fix.clone(),
                        note: Some("Retake it in daylight.".into()),
                    },
                ),
                (
                    "000-123-457-00000",
                    TinState::NeedsFix {
                        reasons: fix,
                        note: None,
                    },
                ),
                ("000-000-000-00000", TinState::Approved),
                ("111-111-114-00001", TinState::Pending),
            ] {
                server.add_tin(EMAIL, tin, state);
            }
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles?include=all", server.url());
            let (status, _, body) = raw(reqwest::Method::GET, &url, &token, None).await;
            assert_eq!(status, 200);
            assert_eq!(body["include"], "all");
            let rows = body["profiles"].as_array().unwrap();
            assert_eq!(rows.len(), 8);
            for row in rows {
                let next = row["next"].as_str().unwrap();
                assert_eq!(next == "fix", !row["action"].is_null(), "{row}");
                assert_eq!(next == "send", row["can_send"] == true, "{row}");
                let test = ["000-000-000", "111-111-114"]
                    .iter()
                    .any(|root| row["tin"].as_str().unwrap().starts_with(root));
                assert_eq!(row["test_only"] == true, test, "{row}");
            }
            // Those that send first, then paused, then the rest oldest first.
            let statuses: Vec<&str> = rows
                .iter()
                .map(|row| row["status"].as_str().unwrap())
                .collect();
            assert_eq!(
                statuses,
                [
                    "approved",
                    "approved",
                    "approved",
                    "paused",
                    "unverified",
                    "pending",
                    "needs_fix",
                    "pending"
                ]
            );

            let list = client(&server.url(), &token).account_tins(0).await.unwrap();
            assert!(list.complete && !list.stale);
            assert_eq!(list.rows.len(), 8);
            for row in &list.rows {
                assert_eq!(row.next == Next::Fix, row.action_url.is_some(), "{row:?}");
                assert_eq!(row.next == Next::Send, row.can_send, "{row:?}");
                assert!(row.message.is_some(), "{row:?}");
            }
            let test = list.find(&key("000000000")).unwrap();
            assert!(test.test_only && test.can_send && test.next == Next::Send);
            assert!(list.find(&key("111-111-114-001")).unwrap().test_only);
            let fixing = list.find(&key("000123457")).unwrap();
            assert_eq!(fixing.reasons, ["A photo is too blurry to read."]);
            assert_eq!(fixing.note, None, "the later claim replaced the first");
            assert!(fixing.action_url.as_deref().unwrap().ends_with("/fix"));
            assert!(
                list.find(&key("000123455"))
                    .unwrap()
                    .action_url
                    .as_deref()
                    .unwrap()
                    .ends_with("/verify")
            );

            let books = server.token_with_scope(EMAIL, "books");
            let (_, _, other) = raw(reqwest::Method::GET, &url, &books, None).await;
            for (row, app) in other["profiles"].as_array().unwrap().iter().zip(rows) {
                assert_eq!(row["next"], app["next"]);
                assert!(row["action"].is_null() && row.get("tin").is_none(), "{row}");
            }
            // The older modes have no next.
            for older in ["", "?include=pending"] {
                let (_, _, body) = raw(
                    reqwest::Method::GET,
                    &format!("{}/api/tax-profiles{older}", server.url()),
                    &token,
                    None,
                )
                .await;
                let rows = body["profiles"].as_array().unwrap();
                assert!(!rows.is_empty() && rows.iter().all(|row| row.get("next").is_none()));
            }
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn confirmation_email_follows_the_tin_mail_rule() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                seed_tins: vec![(
                    EMAIL.into(),
                    "000-222-333-00000".into(),
                    "Alpha Services".into(),
                    TinState::Approved,
                )],
                ..MockOptions::default()
            })
            .await;
            let list = client(&server.url(), &server.app_token(EMAIL))
                .account_tins(0)
                .await
                .unwrap();
            let row = list.find(&key("00022233300000")).unwrap();
            assert_eq!(
                row.confirmation_email.as_deref(),
                Some("000222333@buwiz.com")
            );
            // A test TIN never carries one.
            let test_row = list.find(&key("00000000000000")).unwrap();
            assert_eq!(test_row.confirmation_email, None);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn copy_follows_the_own_approved_row_rule_and_changes_mid_run() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                copy: ConfirmationCopy::On,
                ..MockOptions::default()
            })
            .await;
            server.add_tin(EMAIL, "000-222-333-00000", TinState::Paused);
            let token = server.app_token(EMAIL);
            let client = client(&server.url(), &token);
            let list = client.account_tins(0).await.unwrap();
            let own = list.find(&key("00022233300000")).unwrap();
            assert_eq!(
                own.copy,
                Some(bir_submit::TinCopy::On {
                    hint: "r***@example.com".into()
                })
            );
            assert_eq!(
                list.find(&key("00000000000000")).unwrap().copy,
                None,
                "a test TIN never carries copy"
            );

            let (status, _, _) = raw(
                reqwest::Method::POST,
                &format!("{}/mock-settings", server.url()),
                "",
                Some(json!({"copy": "waiting"})),
            )
            .await;
            assert_eq!(status, 200);
            let list = client.account_tins(0).await.unwrap();
            let own = list.find(&key("00022233300000")).unwrap();
            let Some(bir_submit::TinCopy::Waiting {
                hint,
                effective_at,
                current_hint,
            }) = &own.copy
            else {
                panic!("waiting copy missing: {:?}", own.copy);
            };
            assert_eq!(hint, "n***@example.com");
            assert_eq!(current_hint.as_deref(), Some("r***@example.com"));
            assert!(*effective_at > unix_now());

            let (status, _, _) = raw(
                reqwest::Method::POST,
                &format!("{}/mock-settings", server.url()),
                "",
                Some(json!({"copy": "off"})),
            )
            .await;
            assert_eq!(status, 200);
            let list = client.account_tins(0).await.unwrap();
            assert_eq!(
                list.find(&key("00022233300000")).unwrap().copy,
                Some(bir_submit::TinCopy::Off)
            );

            let (status, _, _) = raw(
                reqwest::Method::POST,
                &format!("{}/mock-settings", server.url()),
                "",
                Some(json!({"tin_mail": "off"})),
            )
            .await;
            assert_eq!(status, 200);
            let list = client.account_tins(0).await.unwrap();
            assert_eq!(list.find(&key("00022233300000")).unwrap().copy, None);
        }

        /// A copy change of address waits with the old copy as `current_hint`;
        /// turning copy on from off waits with none.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn copy_waiting_from_off_has_no_current_copy_and_a_change_of_address_has_one() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                copy: ConfirmationCopy::Off,
                ..MockOptions::default()
            })
            .await;
            server.add_tin(EMAIL, "000-222-333-00000", TinState::Approved);
            let token = server.app_token(EMAIL);
            let client = client(&server.url(), &token);

            async fn settings(server: &MockAccount, body: Value) -> u16 {
                raw(
                    reqwest::Method::POST,
                    &format!("{}/mock-settings", server.url()),
                    "",
                    Some(body),
                )
                .await
                .0
            }

            assert_eq!(settings(&server, json!({"copy": "waiting"})).await, 200);
            let list = client.account_tins(0).await.unwrap();
            let own = list.find(&key("00022233300000")).unwrap();
            let Some(bir_submit::TinCopy::Waiting {
                effective_at,
                current_hint,
                ..
            }) = &own.copy
            else {
                panic!("waiting copy missing: {:?}", own.copy);
            };
            assert_eq!(
                *current_hint, None,
                "turning copy on has no current copy to wait out"
            );
            let first_effective = *effective_at;

            // The effective time is stable across reads.
            let list = client.account_tins(0).await.unwrap();
            let Some(bir_submit::TinCopy::Waiting {
                effective_at: again,
                ..
            }) = &list.find(&key("00022233300000")).unwrap().copy
            else {
                panic!("waiting copy missing on the second read");
            };
            assert_eq!(*again, first_effective);

            // From on, the change of address waits with the old copy.
            assert_eq!(settings(&server, json!({"copy": "on"})).await, 200);
            assert_eq!(settings(&server, json!({"copy": "waiting"})).await, 200);
            let list = client.account_tins(0).await.unwrap();
            let Some(bir_submit::TinCopy::Waiting {
                effective_at,
                current_hint,
                ..
            }) = &list.find(&key("00022233300000")).unwrap().copy
            else {
                panic!("waiting copy missing after the change of address");
            };
            assert_eq!(current_hint.as_deref(), Some("r***@example.com"));
            assert_eq!(
                *effective_at, first_effective,
                "the mock's waiting time is the one fixed instant"
            );
            assert_eq!(*effective_at, COPY_WAITING_EFFECTIVE_AT);
        }

        /// A row the person's own account does not hold approved (someone else
        /// owns it) never carries the copy state.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn copy_is_absent_on_a_row_owned_elsewhere() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                copy: ConfirmationCopy::On,
                ..MockOptions::default()
            })
            .await;
            // The other account owns the root approved; EMAIL's row is not
            // approved, so for EMAIL it reads owned elsewhere.
            server.add_tin(
                "other@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            server.add_tin(EMAIL, "000-222-333-00000", TinState::Unverified);
            let token = server.app_token(EMAIL);
            let client = client(&server.url(), &token);
            let list = client.account_tins(0).await.unwrap();
            let own = list.find(&key("00022233300000")).unwrap();
            assert_eq!(own.confirmation_email, None);
            assert_eq!(own.copy, None, "a row owned elsewhere never carries copy");
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn confirmation_email_is_absent_while_tin_mail_is_off_and_staff_only_for_staff() {
            let server = server(MockOptions {
                staff: vec!["boss@example.test".into()],
                seed_tins: vec![
                    (
                        EMAIL.into(),
                        "000-222-333-00000".into(),
                        "Alpha Services".into(),
                        TinState::Approved,
                    ),
                    (
                        "boss@example.test".into(),
                        "000-222-333-00000".into(),
                        "Alpha Services".into(),
                        TinState::Approved,
                    ),
                ],
                ..MockOptions::default()
            })
            .await;
            // off: nobody sees it.
            let list = client(&server.url(), &server.app_token(EMAIL))
                .account_tins(0)
                .await
                .unwrap();
            assert_eq!(
                list.find(&key("00022233300000"))
                    .unwrap()
                    .confirmation_email,
                None
            );
            // staff: the staff account sees it, the plain one does not.
            let (status, _, _) = raw(
                reqwest::Method::POST,
                &format!("{}/mock-settings", server.url()),
                "",
                Some(json!({"tin_mail": "staff"})),
            )
            .await;
            assert_eq!(status, 200);
            let boss = client(&server.url(), &server.app_token("boss@example.test"))
                .account_tins(0)
                .await
                .unwrap();
            assert_eq!(
                boss.find(&key("00022233300000"))
                    .unwrap()
                    .confirmation_email
                    .as_deref(),
                Some("000222333@buwiz.com")
            );
            let plain = client(&server.url(), &server.app_token(EMAIL))
                .account_tins(0)
                .await
                .unwrap();
            assert_eq!(
                plain
                    .find(&key("00022233300000"))
                    .unwrap()
                    .confirmation_email,
                None
            );
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn shares_carry_the_owners_address_only_on_a_live_file_grant_of_an_approved_row() {
            let owner = "owner@example.test";
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                seed_tins: vec![
                    (
                        owner.into(),
                        "000-222-333-00000".into(),
                        "Alpha Services".into(),
                        TinState::Approved,
                    ),
                    (
                        owner.into(),
                        "000-444-555-00000".into(),
                        "Bravo Consulting".into(),
                        TinState::Approved,
                    ),
                ],
                ..MockOptions::default()
            })
            .await;
            server.add_share(owner, "000222333", "00000", "file", EMAIL);
            server.add_share(owner, "000444555", "00000", "view", EMAIL);
            let list = client(&server.url(), &server.app_token(EMAIL))
                .account_tins(0)
                .await
                .unwrap();
            let file_row = list.find(&key("00022233300000")).unwrap();
            assert_eq!(
                file_row.confirmation_email.as_deref(),
                Some("000222333@buwiz.com")
            );
            assert!(file_row.shared.is_some());
            assert!(file_row.can_send);
            assert_eq!(
                file_row.copy, None,
                "a shared row never carries the owner's copy"
            );
            let view_row = list.find(&key("00044455500000")).unwrap();
            assert_eq!(view_row.confirmation_email, None);
            assert_eq!(view_row.copy, None);
            assert!(!view_row.can_send);
        }
        /// A start-up seed lands as an approved row with its own registered
        /// name, beside the two automatic test roots.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn seed_tins_start_approved_with_their_names() {
            let server = server(MockOptions {
                seed_tins: vec![
                    (
                        EMAIL.into(),
                        "000-222-333-00000".into(),
                        "Alpha Services".into(),
                        TinState::Approved,
                    ),
                    (
                        EMAIL.into(),
                        "000-444-555-00000".into(),
                        "Bravo Consulting".into(),
                        TinState::Approved,
                    ),
                ],
                ..MockOptions::default()
            })
            .await;
            let list = client(&server.url(), &server.app_token(EMAIL))
                .account_tins(0)
                .await
                .unwrap();
            for (tin, name) in [
                ("00022233300000", "Alpha Services"),
                ("00044455500000", "Bravo Consulting"),
            ] {
                let row = list.find(&key(tin)).unwrap();
                assert_eq!(row.registered_name, name);
                assert_eq!(row.status, bir_submit::TinStatus::Approved);
            }
        }

        /// D29/D25's list carrier: `include=all,details` answers the sharing fields
        /// and the details carrier, and ownership in another seeded account is true.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn include_all_details_carries_d29_and_the_details_fields() {
            let server = server(MockOptions::default()).await;
            server.add_tin(EMAIL, "000-123-453-00000", TinState::Unverified);
            server.add_tin(
                "owner-two@example.test",
                "000-123-453-00000",
                TinState::Approved,
            );
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles?include=all,details", server.url());
            let (status, _, body) = raw(reqwest::Method::GET, &url, &token, None).await;
            assert_eq!(status, 200);
            let row = body["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["tin"] == "000-123-453-00000")
                .unwrap();
            assert_eq!(row["owned_elsewhere"], true);
            assert!(row["access_request"].is_null());
            assert!(row["shared"].is_null());
            assert_eq!(row["details"]["registered_name"], "SYNTHETIC TAXPAYER");
            // A trade name of none is absent, never an empty string (D24).
            assert!(row["details"]["trade_name"].is_null());
            assert_eq!(row["details_version"], 0);
            assert!(row["details_updated_at"].is_null());

            let details_url = format!(
                "{}/api/tax-profiles/{}/details",
                server.url(),
                row["id"].as_str().unwrap()
            );
            let (status, _, details) = raw(reqwest::Method::GET, &details_url, &token, None).await;
            assert_eq!(status, 200, "{details}");
            assert_eq!(details["version"], 0);
            assert!(details["updated_at"].is_null());
            assert_eq!(details["details"]["registered_name"], "SYNTHETIC TAXPAYER");
            let other = server.app_token("owner-two@example.test");
            let (status, _, refusal) = raw(reqwest::Method::GET, &details_url, &other, None).await;
            assert_eq!(status, 404, "{refusal}");
            assert_eq!(refusal["error"]["code"], "not_found");

            let list = client(&server.url(), &token).account_tins(0).await.unwrap();
            let row = list.find(&key("00012345300000")).unwrap();
            assert!(row.owned_elsewhere);
            assert!(row.access_request.is_none());
            assert!(row.shared.is_none());
            assert_eq!(row.details_version, Some(0));
        }

        /// Two accounts ask, answer and read the row shapes through the same
        /// app token and API the app uses. View, full, held and ended also
        /// decide the ticket's sharing refusal.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn sharing_two_accounts_flow_rows_and_ticket_refusals() {
            const OWNER: &str = "owner@example.test";
            let server = server(MockOptions::default()).await;
            let tin = "000-123-453-00000";
            server.add_tin(OWNER, tin, TinState::Approved);
            let asker_row = server.add_tin(EMAIL, tin, TinState::Unverified);
            let owner_token = server.app_token(OWNER);
            let asker_token = server.app_token(EMAIL);
            let owner = client(&server.url(), &owner_token);
            let asker = client(&server.url(), &asker_token);

            let asked = asker.ask_to_file(&asker_row).await.unwrap();
            assert_eq!(asked.id, "ask-1");
            assert_eq!(asked.tax_profile_id, asker_row);
            assert_eq!(asked.state, "open");
            let requests = owner.access_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].id, "ask-1");
            assert_eq!(requests[0].requester_email, EMAIL);
            assert_eq!(requests[0].tin_masked, "***-***-453-00000");
            assert_eq!(requests[0].tax_profile_id, asker_row);
            let answered = owner
                .answer_access_request("ask-1", bir_submit::ShareAnswer::Decline)
                .await
                .unwrap();
            assert_eq!(answered.state, "declined");
            assert!(answered.answered_at.is_some());
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345300000"))
                .unwrap()
                .clone();
            assert_eq!(
                row.access_request.unwrap().state,
                bir_submit::tins::AccessRequestState::Declined
            );
            assert!(row.shared.is_none());
            assert!(!row.can_send);
            assert_eq!(
                asker.ask_to_file(&asker_row).await.unwrap_err().to_string(),
                "You can ask again 7 days after a decline."
            );

            asker.test_sharing(tin, "state", "none").await.unwrap();
            let asked = asker.ask_to_file(&asker_row).await.unwrap();
            owner
                .answer_access_request(&asked.id, bir_submit::ShareAnswer::View)
                .await
                .unwrap();
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345300000"))
                .unwrap()
                .clone();
            assert_eq!(row.shared.unwrap().role, bir_submit::tins::ShareRole::View);
            assert_eq!(
                row.access_request.unwrap().state,
                bir_submit::tins::AccessRequestState::View
            );
            assert_eq!(row.status, bir_submit::TinStatus::Unverified);
            assert!(!row.can_send);
            let ticket_url = format!("{}/api/tickets", server.url());
            let (status, _, refusal) = raw(
                reqwest::Method::POST,
                &ticket_url,
                &asker_token,
                Some(json!({"tin":"00012345300000"})),
            )
            .await;
            assert_eq!(status, 403);
            assert_eq!(refusal["error"]["code"], "tin_view_only");
            assert_eq!(
                refusal["error"]["message"],
                "You can view this TIN, but the owner did not allow filing for it."
            );

            let tin2 = "000-123-454-00000";
            server.add_tin(OWNER, tin2, TinState::Approved);
            let asker_row2 = server.add_tin(EMAIL, tin2, TinState::Unverified);
            let asked = asker.ask_to_file(&asker_row2).await.unwrap();
            owner
                .answer_access_request(&asked.id, bir_submit::ShareAnswer::File)
                .await
                .unwrap();
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345400000"))
                .unwrap()
                .clone();
            assert_eq!(
                row.shared.as_ref().unwrap().role,
                bir_submit::tins::ShareRole::File
            );
            assert_eq!(
                row.access_request.as_ref().unwrap().state,
                bir_submit::tins::AccessRequestState::File
            );
            assert_eq!(row.status, bir_submit::TinStatus::Approved);
            assert!(row.can_send);
            let (status, _, refusal) = raw(
                reqwest::Method::POST,
                &ticket_url,
                &asker_token,
                Some(json!({"tin":"00012345400000"})),
            )
            .await;
            assert_eq!(status, 403);
            assert_ne!(refusal["error"]["code"], "tin_view_only");
            assert_ne!(refusal["error"]["code"], "tin_share_ended");

            asker.test_sharing(tin2, "state", "held").await.unwrap();
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345400000"))
                .unwrap()
                .clone();
            assert_eq!(
                row.shared.as_ref().unwrap().role,
                bir_submit::tins::ShareRole::File
            );
            assert_eq!(row.status, bir_submit::TinStatus::Unverified);
            assert!(!row.can_send);
            let (_, _, refusal) = raw(
                reqwest::Method::POST,
                &ticket_url,
                &asker_token,
                Some(json!({"tin":"00012345400000"})),
            )
            .await;
            assert_eq!(refusal["error"]["code"], "tin_paused");

            asker.test_sharing(tin2, "state", "full").await.unwrap();
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345400000"))
                .unwrap()
                .clone();
            assert_eq!(row.status, bir_submit::TinStatus::Approved);
            assert!(row.can_send);

            asker.test_sharing(tin2, "state", "ended").await.unwrap();
            let row = asker
                .account_tins(0)
                .await
                .unwrap()
                .find(&key("00012345400000"))
                .unwrap()
                .clone();
            assert!(row.shared.is_none());
            assert_eq!(
                row.access_request.as_ref().unwrap().state,
                bir_submit::tins::AccessRequestState::File
            );
            let (_, _, refusal) = raw(
                reqwest::Method::POST,
                &ticket_url,
                &asker_token,
                Some(json!({"tin":"00012345400000"})),
            )
            .await;
            assert_eq!(refusal["error"]["code"], "tin_share_ended");
            assert_eq!(
                refusal["error"]["message"],
                "Sharing of this TIN with your account has ended."
            );

            asker.test_sharing(tin2, "state", "limited").await.unwrap();
            let ask_url = format!(
                "{}/api/tax-profiles/{asker_row2}/access-request",
                server.url()
            );
            let (status, retry_after, refusal) =
                raw(reqwest::Method::POST, &ask_url, &asker_token, None).await;
            assert_eq!(status, 429);
            assert_eq!(retry_after.as_deref(), Some("720"));
            assert_eq!(refusal["error"]["code"], "rate_limited");
        }

        /// The sixth ask of one sign-in is rate limited; fifty open asks on
        /// the owner's row answer alike with a day of wait.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn sharing_ask_limits_cover_the_sign_in_and_the_owner_row() {
            const OWNER: &str = "owner@example.test";
            let server = server(MockOptions::default()).await;
            let asker_token = server.app_token(EMAIL);
            let asker = client(&server.url(), &asker_token);
            for index in 0..6 {
                let tin = format!("00020{index:04}");
                server.add_tin(OWNER, &tin, TinState::Approved);
                let row = server.add_tin(EMAIL, &tin, TinState::Unverified);
                let asked = asker.ask_to_file(&row).await;
                if index < 5 {
                    assert!(asked.is_ok(), "{index}: {asked:?}");
                } else {
                    let error = asked.unwrap_err();
                    assert_eq!(error.code(), "rate_limited");
                    assert_eq!(
                        error.to_string(),
                        "You can't ask right now. Try again in 1 hour."
                    );
                }
            }

            let target = "000-987-654-00000";
            const QUEUE_OWNER: &str = "queue-owner@example.test";
            server.add_tin(QUEUE_OWNER, target, TinState::Approved);
            let owner_token = server.app_token(QUEUE_OWNER);
            let owner = client(&server.url(), &owner_token);
            for index in 0..MAX_OPEN_ASKS_PER_ROW {
                owner
                    .test_sharing(target, "ask", &format!("asker{index}@example.test"))
                    .await
                    .unwrap();
            }
            assert_eq!(owner.access_requests().await.unwrap().len(), 50);
            let waiting_asker = "waiting@example.test";
            let waiting_token = server.app_token(waiting_asker);
            let waiting = client(&server.url(), &waiting_token);
            let row = server.add_tin(waiting_asker, target, TinState::Unverified);
            let error = waiting.ask_to_file(&row).await.unwrap_err();
            assert_eq!(error.code(), "rate_limited");
            assert_eq!(
                error.to_string(),
                "You can't ask right now. Try again tomorrow."
            );
        }

        /// Past the read limit the mock answers `429 rate_limited` with `Retry-After`; the client keeps its list and
        /// asks nothing more until then. Another sign-in has its own limit.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_read_limit_answers_429_and_the_client_keeps_its_list() {
            let server = server(MockOptions {
                tax_profile_reads: 2,
                ..MockOptions::default()
            })
            .await;
            server.add_tin(EMAIL, "000123453", TinState::Approved);
            let token = server.app_token(EMAIL);
            let app = client(&server.url(), &token);
            let first = app.account_tins(0).await.unwrap();
            let url = format!("{}/api/tax-profiles", server.url());
            let (status, retry_after, body) = raw(reqwest::Method::GET, &url, &token, None).await;
            assert_eq!(status, 200, "{body}");
            let (status, retry_after_2, body) = raw(reqwest::Method::GET, &url, &token, None).await;
            assert_eq!(retry_after, None);
            assert_eq!(status, 429);
            assert_eq!(body["error"]["code"], "rate_limited");
            assert_eq!(
                body["error"]["message"],
                "Too many requests. Try again in 10 minutes."
            );
            let seconds: u64 = retry_after_2.unwrap().parse().unwrap();
            assert!((590..=600).contains(&seconds), "{seconds}");

            let kept = app.account_tins(0).await.unwrap();
            assert!(kept.stale);
            assert_eq!(kept.rows, first.rows);
            assert!(app.account_tins(0).await.unwrap().stale);
            app.invalidate_account_tins();
            assert!(matches!(
                app.account_tins(0).await,
                Err(TinsError::RateLimited { .. })
            ));

            let again = server.app_token(EMAIL);
            let (status, _, _) = raw(reqwest::Method::GET, &url, &again, None).await;
            assert_eq!(status, 200, "a sign-in of its own");
        }

        /// What the app adds is saved as not verified, under its kind and 14-digit TIN, and lists as Fix with its
        /// Verify link.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn an_add_from_the_app_lists_as_fix() {
            let server = server(MockOptions::default()).await;
            let app = client(&server.url(), &server.app_token(EMAIL));
            let added = app
                .add_account_tin(
                    TinKind::NonIndividual,
                    &key("000123453002"),
                    " Dela Cruz Corp ",
                    None,
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(added.next, Next::Fix);
            assert!(added.action_url.as_deref().unwrap().ends_with("/verify"));
            app.add_account_tin(
                TinKind::Individual,
                &key("000123460"),
                "Dela Cruz Juan",
                Some("Juan's"),
            )
            .await
            .unwrap();
            assert_eq!(
                server.tins_of(EMAIL),
                [
                    (
                        "personal".to_owned(),
                        "000-000-000-00000".to_owned(),
                        "TEST TIN".to_owned(),
                        TinState::Approved
                    ),
                    (
                        "personal".to_owned(),
                        "111-111-114-00000".to_owned(),
                        "TEST TIN".to_owned(),
                        TinState::Approved
                    ),
                    (
                        "business".to_owned(),
                        "000-123-453-00002".to_owned(),
                        "Dela Cruz Corp".to_owned(),
                        TinState::Unverified
                    ),
                    (
                        "personal".to_owned(),
                        "000-123-460-00000".to_owned(),
                        "Dela Cruz Juan".to_owned(),
                        TinState::Unverified
                    ),
                ]
            );
            let list = app.account_tins(60).await.unwrap();
            assert_eq!(list.find(&key("000123453002")).unwrap().next, Next::Fix);
            assert_eq!(server.tax_profile_posts(), 2);
        }

        /// The opt-in approval is exactly the add the app made: with it staff's approval is immediate;
        /// without it the same add still waits unverified. A TIN another account already holds active
        /// is never approved by the opt-in and still lists as owned elsewhere.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn approve_added_tins_controls_an_add_from_the_app() {
            for (approve, next, state) in [
                (false, Next::Fix, TinState::Unverified),
                (true, Next::Send, TinState::Approved),
            ] {
                let server = server(MockOptions {
                    approve_added_tins: approve,
                    ..MockOptions::default()
                })
                .await;
                let app = client(&server.url(), &server.app_token(EMAIL));
                let added = app
                    .add_account_tin(
                        TinKind::Individual,
                        &key("000123461"),
                        "Dela Cruz Juan",
                        None,
                    )
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(added.next, next);
                assert_eq!(added.action_url.is_some(), !approve);
                assert!(
                    server
                        .tins_of(EMAIL)
                        .iter()
                        .any(|(_, tin, _, held)| { tin == "000-123-461-00000" && *held == state }),
                    "{:?}",
                    server.tins_of(EMAIL)
                );
            }

            for held in [TinState::Approved, TinState::Paused] {
                let server = server(MockOptions {
                    approve_added_tins: true,
                    ..MockOptions::default()
                })
                .await;
                server.add_tin("owner@example.test", "000123462", held);
                let app = client(&server.url(), &server.app_token("other@example.test"));
                let added = app
                    .add_account_tin(
                        TinKind::Individual,
                        &key("000123462"),
                        "Dela Cruz Juan",
                        None,
                    )
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(added.next, Next::Fix);
                assert!(added.action_url.is_some());
                assert!(
                    server
                        .tins_of("other@example.test")
                        .iter()
                        .any(|(_, tin, _, held)| {
                            tin == "000-123-462-00000" && *held == TinState::Unverified
                        }),
                    "{:?}",
                    server.tins_of("other@example.test")
                );
                let listed = app.account_tins(0).await.unwrap();
                assert!(listed.find(&key("00012346200000")).unwrap().owned_elsewhere);
            }
        }

        /// Every refusal of `POST /api/tax-profiles`, each set up on the mock, reaches the app as its own case.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_mock_refuses_each_add_with_its_code() {
            let server = server(MockOptions {
                tax_profile_adds: 100,
                ..MockOptions::default()
            })
            .await;
            server.add_tin(EMAIL, "000123453", TinState::Approved);
            server.add_tin(EMAIL, "000123454", TinState::Paused);
            server.add_tin(EMAIL, "000123455", TinState::Unverified);
            server.add_tin(EMAIL, "000123456", TinState::Pending);
            server.add_tin(
                EMAIL,
                "000123457",
                TinState::NeedsFix {
                    reasons: Vec::new(),
                    note: None,
                },
            );
            let token = server.app_token(EMAIL);
            let app = client(&server.url(), &token);
            let add = |tin: &'static str| {
                let app = &app;
                async move {
                    app.add_account_tin(TinKind::Individual, &key(tin), "Dela Cruz Juan", None)
                        .await
                }
            };
            assert_eq!(add("000123453").await, Err(AddTinError::TinAlreadyActive));
            assert_eq!(add("000123454").await, Err(AddTinError::TinAlreadyActive));
            assert_eq!(add("000123455").await, Err(AddTinError::TinAlreadyAdded));
            assert_eq!(
                add("000123456").await,
                Err(AddTinError::ClaimAlreadyPending)
            );
            assert_eq!(
                add("000123457").await,
                Err(AddTinError::ClaimAlreadyPending)
            );
            assert_eq!(add("000000000").await, Err(AddTinError::TestTin));
            assert_eq!(add("111111114").await, Err(AddTinError::TestTin));
            // Another account's TIN reads like a free one.
            server.add_tin("other@example.test", "000123458", TinState::Approved);
            assert!(add("000123458").await.is_ok());

            // What the client never sends: the server's own checks.
            let url = format!("{}/api/tax-profiles", server.url());
            let post = |body: Value| raw(reqwest::Method::POST, &url, &token, Some(body));
            let named = "Ñ".repeat(150);
            for (body, code) in [
                (
                    json!({"kind":"personal","tin":"000-123-46","registered_name":"X"}),
                    "bad_tin",
                ),
                (
                    json!({"kind":"personal","tin":"000123461","registered_name":"  "}),
                    "name_missing",
                ),
                (
                    json!({"kind":"personal","tin":"000123461","registered_name":named}),
                    "name_too_long",
                ),
                (
                    json!({"kind":"personal","tin":"000123461","registered_name":"X","trade_name":named}),
                    "name_too_long",
                ),
                (
                    json!({"kind":"partnership","tin":"000123461","registered_name":"X"}),
                    "bad_request",
                ),
                (
                    json!({"tin":"000123461","registered_name":"X"}),
                    "bad_request",
                ),
                (json!(["not", "an", "object"]), "bad_request"),
            ] {
                let (status, _, answer) = post(body.clone()).await;
                assert_eq!(
                    (status, answer["error"]["code"].as_str()),
                    (400, Some(code)),
                    "{body}"
                );
            }

            // Another app's token: 403, as `require_app` answers.
            let books = client(&server.url(), &server.token_with_scope(EMAIL, "books"));
            assert_eq!(
                books
                    .add_account_tin(TinKind::Individual, &key("000123462"), "X", None)
                    .await,
                Err(AddTinError::Forbidden)
            );

            // The cap of unverified TINs.
            let crowded = "crowded@example.test";
            for n in 0..MAX_UNVERIFIED {
                server.add_tin(crowded, &format!("000200{n:03}"), TinState::Unverified);
            }
            let full = client(&server.url(), &server.app_token(crowded));
            let refused = full
                .add_account_tin(TinKind::Individual, &key("000300000"), "X", None)
                .await
                .unwrap_err();
            assert_eq!(refused, AddTinError::TooManyUnverified);
            assert_eq!(
                refused.to_string(),
                "Your account has 20 TINs waiting to be verified. Verify or remove one on your account first."
            );
        }

        /// Two accounts can hold the mock's deterministic row id. A phone upload
        /// still lands only on the account whose hand-off link was opened.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_phone_handoff_writes_the_row_of_its_own_account() {
            let server = server(MockOptions::default()).await;
            let other = "other@example.test";
            let make = |email: &str| {
                let url = format!("{}/api/tax-profiles", server.url());
                let token = server.app_token(email);
                async move {
                    raw(
                        reqwest::Method::POST,
                        &url,
                        &token,
                        Some(json!({"kind":"personal","tin":"00012345500000","registered_name":"SAME ROW"})),
                    )
                    .await
                }
            };
            let (_, _, other_created) = make(other).await;
            let (_, _, owner_created) = make(EMAIL).await;
            assert_eq!(
                other_created["profile"]["id"],
                owner_created["profile"]["id"]
            );
            let id = owner_created["profile"]["id"].as_str().unwrap().to_owned();
            let owner_token = server.app_token(EMAIL);
            let handoff_url = format!("{}/api/tax-profiles/{id}/handoff", server.url());
            let (status, _, answer) = raw(
                reqwest::Method::POST,
                &handoff_url,
                &owner_token,
                Some(json!({"kinds":["tin_id"]})),
            )
            .await;
            assert_eq!(status, 201, "{answer}");
            let phone = answer["handoff"]["url"].as_str().unwrap().to_owned();
            // The answer displays the account-site origin, as the real QR link
            // does. The test phone uses the same loopback path instead.
            let path = &phone[phone.find("/handoff/").expect("the hand-off path")..];
            let uploaded = reqwest::Client::new()
                .put(format!("{}{path}/tin_id", server.url()))
                .body(b"\x89PNG\r\n\x1a\n".to_vec())
                .send()
                .await
                .unwrap();
            assert_eq!(uploaded.status(), 200);

            let owner_read = raw(
                reqwest::Method::GET,
                &format!("{}/api/tax-profiles/{id}", server.url()),
                &owner_token,
                None,
            )
            .await
            .2;
            let other_read = raw(
                reqwest::Method::GET,
                &format!("{}/api/tax-profiles/{id}", server.url()),
                &server.app_token(other),
                None,
            )
            .await
            .2;
            assert_eq!(
                owner_read["profile"]["verification"]["documents"]
                    .as_array()
                    .unwrap()
                    .len(),
                1,
                "{owner_read}"
            );
            assert_eq!(
                other_read["profile"]["verification"]["documents"]
                    .as_array()
                    .unwrap()
                    .len(),
                0,
                "{other_read}"
            );
        }

        /// A refused send-for-review validates first: even a valid name change
        /// in its body is not stored when a required paper is missing.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_refused_send_for_review_does_not_store_the_new_name() {
            let server = server(MockOptions::default()).await;
            let token = server.app_token(EMAIL);
            let created = raw(
                reqwest::Method::POST,
                &format!("{}/api/tax-profiles", server.url()),
                &token,
                Some(json!({"kind":"personal","tin":"00012345500000","registered_name":"ORIGINAL NAME"})),
            )
            .await
            .2;
            let id = created["profile"]["id"].as_str().unwrap();
            let (status, _, answer) = raw(
                reqwest::Method::POST,
                &format!("{}/api/tax-profiles/{id}/send-for-review", server.url()),
                &token,
                Some(json!({"registered_name":"CHANGED NAME"})),
            )
            .await;
            assert_eq!(status, 409, "{answer}");
            assert_eq!(answer["error"]["code"], "need_tin_id");
            let row = server
                .tins_of(EMAIL)
                .into_iter()
                .find(|(_, tin, _, _)| tin == "000-123-455-00000")
                .expect("the created row");
            assert_eq!(row.2, "ORIGINAL NAME");
        }

        async fn insert_confirmation(url: &str, body: Value) -> Value {
            let response = reqwest::Client::new()
                .post(format!("{url}/lab/bir-confirmations"))
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 201);
            response.json().await.unwrap()
        }

        /// The final feed contract: 50 a page in `(stored_at, id)` order, an opaque cursor, exact
        /// bad-request cursors, the Buwiz address on the TIN row, and no-store answers.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_confirmation_feed_pages_newest_first_and_checks_the_cursor() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                ..MockOptions::default()
            })
            .await;
            let token = server.app_token(EMAIL);
            server.add_tin(EMAIL, "123456788", TinState::Approved);
            let raw_mail =
                data_encoding::BASE64.encode(b"Subject: BIR confirmation\r\n\r\nreceived");
            for index in 0..51 {
                insert_confirmation(
                    &server.url(),
                    json!({
                        "account_email": EMAIL,
                        "tin": "12345678800000",
                        "raw_base64": raw_mail,
                        "stored_at": 1_767_000_000_i64 + index,
                        "received_at": 1_767_000_000_i64,
                        "form_type": "2551Q",
                        "period": "2026Q1"
                    }),
                )
                .await;
            }
            let client = reqwest::Client::new();
            let first = client
                .get(format!("{}/api/bir-confirmations", server.url()))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(first.status(), 200);
            assert_eq!(first.headers()["cache-control"], "no-store");
            let first: Value = first.json().await.unwrap();
            let rows = first["confirmations"].as_array().unwrap();
            assert_eq!(rows.len(), CONFIRMATION_PAGE);
            assert_eq!(rows[0]["stored_at"], 1_767_000_050_i64);
            let times: Vec<i64> = rows
                .iter()
                .map(|row| row["stored_at"].as_i64().unwrap())
                .collect();
            assert!(times.windows(2).all(|pair| pair[0] > pair[1]), "{times:?}");
            assert!(first["next_cursor"].as_str().is_some(), "{first}");
            let second = client
                .get(format!(
                    "{}/api/bir-confirmations?cursor={}",
                    server.url(),
                    urlencoding::encode(first["next_cursor"].as_str().unwrap())
                ))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(second.status(), 200);
            let second: Value = second.json().await.unwrap();
            assert_eq!(second["confirmations"].as_array().unwrap().len(), 1);
            assert!(second["next_cursor"].is_null(), "{second}");

            for cursor in [
                "not-a-cursor".to_owned(),
                data_encoding::BASE64
                    .encode(b"9223372036854775807:018c2f7e-0000-7000-8000-000000000000"),
                // 10000-01-01: numeric, but outside the server's clock range.
                data_encoding::BASE64.encode(b"253402300800:018c2f7e-0000-7000-8000-000000000000"),
            ] {
                let (status, _, answer) = raw(
                    reqwest::Method::GET,
                    &format!(
                        "{}/api/bir-confirmations?cursor={}",
                        server.url(),
                        urlencoding::encode(&cursor)
                    ),
                    &token,
                    None,
                )
                .await;
                assert_eq!(status, 400, "{answer}");
                assert_eq!(answer["error"]["code"], "bad_request");
            }

            let (_, _, tins) = raw(
                reqwest::Method::GET,
                &format!("{}/api/tax-profiles?include=all,details", server.url()),
                &token,
                None,
            )
            .await;
            let row = tins["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["tin"] == "123-456-788-00000")
                .unwrap();
            assert_eq!(row["confirmation_email"], "123456788@buwiz.com", "{row}");
        }

        /// Item and raw reads expose the ticket only to the account it was issued to, return exact
        /// raw bytes, stay listed while the TIN row is paused, disappear when TIN_MAIL holds the
        /// account back, and share the 120-read limit.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn confirmation_item_raw_visibility_and_rate_limit_follow_the_contract() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                ..MockOptions::default()
            })
            .await;
            let token = server.app_token(EMAIL);
            let other_token = server.app_token("other@example.test");
            server.add_tin(EMAIL, "123456788", TinState::Approved);
            let exact_raw = [
                b"Subject: BIR confirmation\r\n\r\n".as_slice(),
                &[0xff, 0, 1],
            ]
            .concat();
            let inserted = insert_confirmation(
                &server.url(),
                json!({
                    "account_email": EMAIL,
                    "tin": "12345678800000",
                    "raw_base64": data_encoding::BASE64.encode(&exact_raw),
                    "ticket": "ticket-jti",
                    "ticket_account_email": "sharer@example.test",
                    "bir_received_at": 1_767_000_000_i64,
                }),
            )
            .await;
            let id = inserted["confirmation"]["id"].as_str().unwrap().to_owned();
            assert_eq!(inserted["confirmation"]["ticket"], Value::Null);
            assert_eq!(inserted["confirmation"]["sent_through_share"], true);

            let (status, _, item) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations/{id}", server.url()),
                &token,
                None,
            )
            .await;
            assert_eq!(status, 200, "{item}");
            assert_eq!(item["confirmation"]["sent_through_share"], true);
            let client = reqwest::Client::new();
            let raw_answer = client
                .get(format!("{}/api/bir-confirmations/{id}/raw", server.url()))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(raw_answer.status(), 200);
            assert_eq!(raw_answer.headers()["content-type"], "message/rfc822");
            assert_eq!(raw_answer.headers()["cache-control"], "no-store");
            assert_eq!(
                raw_answer.bytes().await.unwrap().as_ref(),
                exact_raw.as_slice()
            );

            for path in [
                format!("/api/bir-confirmations/{id}"),
                format!("/api/bir-confirmations/{id}/raw"),
            ] {
                let (status, _, _) = raw(
                    reqwest::Method::GET,
                    &format!("{}{path}", server.url()),
                    &other_token,
                    None,
                )
                .await;
                assert_eq!(status, 404);
            }

            server
                .state
                .lock()
                .unwrap()
                .claims
                .iter_mut()
                .find(|claim| claim.root == "123456788" && claim.branch == "00000")
                .unwrap()
                .state = TinState::Paused;
            let (status, _, feed) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations", server.url()),
                &token,
                None,
            )
            .await;
            assert_eq!(status, 200);
            assert_eq!(feed["confirmations"].as_array().unwrap().len(), 1);
            let (status, _, _) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations/{id}", server.url()),
                &token,
                None,
            )
            .await;
            assert_eq!(status, 200);
            let (_, _, tins) = raw(
                reqwest::Method::GET,
                &format!("{}/api/tax-profiles?include=all,details", server.url()),
                &token,
                None,
            )
            .await;
            let row = tins["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["tin"] == "123-456-788-00000")
                .unwrap();
            assert_eq!(row["confirmation_email"], "123456788@buwiz.com", "{row}");

            let held = mock(MockOptions {
                tin_mail: TinMail::Off,
                ..MockOptions::default()
            })
            .await;
            let held_token = held.app_token(EMAIL);
            held.add_tin(EMAIL, "123456788", TinState::Approved);
            let inserted = insert_confirmation(
                &held.url(),
                json!({
                    "account_email": EMAIL,
                    "tin": "12345678800000",
                    "raw_base64": data_encoding::BASE64.encode(b"Subject: held"),
                }),
            )
            .await;
            let held_id = inserted["confirmation"]["id"].as_str().unwrap();
            let (status, _, feed) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations", held.url()),
                &held_token,
                None,
            )
            .await;
            assert_eq!(status, 200);
            assert_eq!(feed["confirmations"].as_array().unwrap().len(), 0);
            for suffix in ["", "/raw"] {
                let (status, _, _) = raw(
                    reqwest::Method::GET,
                    &format!("{}/api/bir-confirmations/{held_id}{suffix}", held.url()),
                    &held_token,
                    None,
                )
                .await;
                assert_eq!(status, 404);
            }

            let limited = mock(MockOptions {
                confirmation_reads: 1,
                tin_mail: TinMail::On,
                ..MockOptions::default()
            })
            .await;
            let limited_token = limited.app_token(EMAIL);
            limited.add_tin(EMAIL, "123456788", TinState::Approved);
            let (status, _, _) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations", limited.url()),
                &limited_token,
                None,
            )
            .await;
            assert_eq!(status, 200);
            let (status, retry_after, answer) = raw(
                reqwest::Method::GET,
                &format!("{}/api/bir-confirmations", limited.url()),
                &limited_token,
                None,
            )
            .await;
            assert_eq!(status, 429, "{answer}");
            assert_eq!(answer["error"]["code"], "rate_limited");
            assert!(retry_after.unwrap().parse::<u64>().unwrap() <= 600);
        }

        /// Past 10 adds a sign-in is refused `429 rate_limited` with `Retry-After`, whatever came of the tries.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_add_limit_answers_429_with_retry_after() {
            let server = server(MockOptions::default()).await;
            server.add_tin(EMAIL, "000123453", TinState::Approved);
            let app = client(&server.url(), &server.app_token(EMAIL));
            for _ in 0..PROFILE_ADDS_PER_SIGN_IN {
                assert_eq!(
                    app.add_account_tin(TinKind::Individual, &key("000123453"), "X", None)
                        .await,
                    Err(AddTinError::TinAlreadyActive)
                );
            }
            let refused = app
                .add_account_tin(TinKind::Individual, &key("000123460"), "X", None)
                .await
                .unwrap_err();
            let AddTinError::RateLimited { retry_after } = refused else {
                panic!("{refused:?}");
            };
            assert!((3590..=3600).contains(&retry_after), "{retry_after}");
            assert_eq!(
                refused.to_string(),
                "Too many tries. Try again in 60 minutes."
            );
            assert!(
                server.tins_of(EMAIL).len() == 3,
                "nothing was added past the two seeded test roots and the one add"
            );
        }

        /// Section 9 roundtrip: a details write replaces the whole object,
        /// raises the version by one, lands in the GET and in the list's
        /// carrier, and a stale version is `409 version_conflict` with
        /// `current`.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn details_put_roundtrip_versions_and_carries() {
            let server = server(MockOptions::default()).await;
            let id = server.add_tin(EMAIL, "000-123-453-00000", TinState::Unverified);
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles/{id}/details", server.url());

            let write = json!({
                "version": 0,
                "details": {
                    "taxpayer_type": "individual",
                    "registered_address": "  1 Example Street, Pasig  ",
                    "zip_code": "1600",
                    "rdo_code": "040",
                    "phone": "09170000000",
                    "email": "juan@example.test",
                    "line_of_business": "Consulting",
                    "birth_date": "1990-01-15"
                }
            });
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["version"], 1);
            assert!(body["updated_at"].as_i64().unwrap() > 0);
            // Text is trimmed before storage.
            assert_eq!(
                body["details"]["registered_address"],
                "1 Example Street, Pasig"
            );
            assert_eq!(body["details"]["zip_code"], "1600");
            // The row's name rides read-only.
            assert_eq!(body["details"]["registered_name"], "SYNTHETIC TAXPAYER");

            let (status, _, got) = raw(reqwest::Method::GET, &url, &token, None).await;
            assert_eq!(status, 200);
            assert_eq!(got["version"], 1);
            assert_eq!(got["details"]["line_of_business"], "Consulting");

            let list = format!("{}/api/tax-profiles?include=all,details", server.url());
            let (status, _, body) = raw(reqwest::Method::GET, &list, &token, None).await;
            assert_eq!(status, 200);
            let row = body["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .unwrap();
            assert_eq!(row["details_version"], 1);
            assert_eq!(row["details"]["zip_code"], "1600");
            assert!(row["details_updated_at"].as_i64().unwrap() > 0);

            // Replace semantics: a field left out of the next write is removed.
            let second = json!({
                "version": 1,
                "details": {
                    "taxpayer_type": "individual",
                    "zip_code": "1100",
                    "birth_date": "1990-01-15"
                }
            });
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(second)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["version"], 2);
            assert_eq!(body["details"]["zip_code"], "1100");
            assert!(body["details"]["registered_address"].is_null());
            assert!(body["details"]["email"].is_null());

            // A present empty branch fact on the head-office row is absent,
            // never a stored blank: only branch rows keep one.
            let head_blank = json!({
                "version": 2,
                "details": {
                    "taxpayer_type": "individual",
                    "zip_code": "",
                    "birth_date": "1990-01-15"
                }
            });
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(head_blank)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["version"], 3);
            assert!(
                body["details"]["zip_code"].is_null(),
                "a head-office empty string is absent: {body}"
            );

            // On a branch row the same empty string is a deliberate blank,
            // not an omitted inherited field: it round-trips as an empty string.
            let branch_id = server.add_tin(EMAIL, "000-123-453-00001", TinState::Unverified);
            let branch_url = format!("{}/api/tax-profiles/{branch_id}/details", server.url());
            let blank = json!({
                "version": 0,
                "details": {
                    "taxpayer_type": "individual",
                    "zip_code": "",
                    "birth_date": "1990-01-15"
                }
            });
            let (status, _, body) =
                raw(reqwest::Method::PUT, &branch_url, &token, Some(blank)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["details"]["zip_code"], "");

            // A stale version is 409 with `current`.
            let stale = json!({"version": 2, "details": {"zip_code": "1601"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(stale)).await;
            assert_eq!(status, 409, "{body}");
            assert_eq!(body["error"]["code"], "version_conflict");
            assert_eq!(body["current"]["version"], 3);
            assert!(
                body["current"]["details"]["zip_code"].is_null(),
                "the head-office blank was never stored"
            );
        }

        /// Section 9's refusals: unknown field, bad values, the birth-date
        /// type rule, the name rules and the write limit.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn details_put_refusals_and_names() {
            let server = server(MockOptions::default()).await;
            let id = server.add_tin(EMAIL, "000-123-453-00000", TinState::Unverified);
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles/{id}/details", server.url());

            // Unknown field.
            let write = json!({"version": 0, "details": {"pin": "123456"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 400);
            assert_eq!(body["error"]["code"], "unknown_field");
            assert_eq!(body["field"], "pin");

            // Bad ZIP.
            let write = json!({"version": 0, "details": {"zip_code": "16001"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 400);
            assert_eq!(body["error"]["code"], "bad_field");
            assert_eq!(body["field"], "zip_code");

            // RDO outside the list.
            let write = json!({"version": 0, "details": {"rdo_code": "999"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 400);
            assert_eq!(body["field"], "rdo_code");

            // A birth date on a non-individual.
            let write = json!({"version": 0, "details": {"taxpayer_type": "corporation", "birth_date": "1990-01-15"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 400);
            assert_eq!(body["field"], "birth_date");

            // The registered name is never cleared.
            let write = json!({"version": 0, "details": {"registered_name": ""}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 400);
            assert_eq!(body["field"], "registered_name");

            // While unverified a rename writes to the row.
            let write = json!({"version": 0, "details": {"registered_name": "Renamed Taxpayer", "zip_code": "1600"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["details"]["registered_name"], "Renamed Taxpayer");
            let list = format!("{}/api/tax-profiles?include=all", server.url());
            let (_, _, body) = raw(reqwest::Method::GET, &list, &token, None).await;
            let row = body["profiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .unwrap();
            assert_eq!(row["registered_name"], "Renamed Taxpayer");
        }

        /// Past `unverified` a different name is `409 name_locked`; the rest of
        /// the object still writes when no name changes.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn details_put_name_locked_after_verification() {
            let server = server(MockOptions::default()).await;
            let id = server.add_tin(EMAIL, "000-123-453-00000", TinState::Approved);
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles/{id}/details", server.url());

            let write = json!({"version": 0, "details": {"registered_name": "A New Name"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 409);
            assert_eq!(body["error"]["code"], "name_locked");

            // The same name after trimming is no change.
            let write = json!({"version": 0, "details": {"registered_name": "  SYNTHETIC TAXPAYER  ", "zip_code": "1600"}});
            let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["details"]["zip_code"], "1600");
        }

        /// The write limit: 60 an hour per sign-in, then `429 rate_limited`
        /// with `Retry-After`; another sign-in has its own.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn details_put_rate_limit() {
            let server = server(MockOptions::default()).await;
            let id = server.add_tin(EMAIL, "000-123-453-00000", TinState::Unverified);
            let token = server.app_token(EMAIL);
            let url = format!("{}/api/tax-profiles/{id}/details", server.url());
            for round in 0..60u64 {
                let write = json!({"version": round, "details": {"zip_code": "1600"}});
                let (status, _, body) = raw(reqwest::Method::PUT, &url, &token, Some(write)).await;
                assert_eq!(status, 200, "round {round}: {body}");
            }
            let write = json!({"version": 60, "details": {"zip_code": "1600"}});
            let (status, retry_after, body) =
                raw(reqwest::Method::PUT, &url, &token, Some(write.clone())).await;
            assert_eq!(status, 429);
            assert_eq!(body["error"]["code"], "rate_limited");
            assert!(retry_after.is_some());

            let other = server.app_token(EMAIL);
            // A fresh sign-in (a new grant session) has its own allowance.
            let (status, _, _) = raw(reqwest::Method::PUT, &url, &other, Some(write)).await;
            assert!(status == 200 || status == 409, "a sign-in of its own");
        }

        /// The client in bir-submit round-trips a write and reads the typed
        /// errors: `VersionConflict` carries the server's current details.
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn details_client_roundtrip_and_conflict() {
            let server = server(MockOptions::default()).await;
            let id = server.add_tin(EMAIL, "000-123-453-00000", TinState::Unverified);
            let token = server.app_token(EMAIL);
            let app = client(&server.url(), &token);

            let written = app
                .details_put(
                    &id,
                    0,
                    &json!({"taxpayer_type": "individual", "zip_code": "1600", "birth_date": "1990-01-15"}),
                )
                .await
                .unwrap();
            assert_eq!(written.version, 1);
            assert_eq!(written.details["zip_code"], "1600");

            let read = app.details_get(&id).await.unwrap();
            assert_eq!(read.version, 1);
            assert_eq!(read.details["taxpayer_type"], "individual");

            // A stale write is a typed conflict carrying `current`.
            let conflict = app
                .details_put(&id, 0, &json!({"zip_code": "1100"}))
                .await
                .unwrap_err();
            match conflict {
                bir_submit::DetailsError::VersionConflict(version, current) => {
                    assert_eq!(version, 1);
                    assert_eq!(current["zip_code"], "1600");
                }
                other => panic!("expected VersionConflict, got {other}"),
            }

            // A bad field names itself.
            let refused = app
                .details_put(&id, 1, &json!({"zip_code": "12345"}))
                .await
                .unwrap_err();
            match refused {
                bir_submit::DetailsError::BadField(field, _) => assert_eq!(field, "zip_code"),
                other => panic!("expected BadField, got {other}"),
            }

            // Another account's row is the same 404 as one that does not exist.
            let stranger = server.app_token("someone-else@example.test");
            let other_app = client(&server.url(), &stranger);
            let missing = other_app.details_get(&id).await.unwrap_err();
            assert!(matches!(missing, bir_submit::DetailsError::NotFound));
        }

        /// One letter for a return of `tin` on the account of `email`, as the lab puts it there.
        fn a_letter(email: &str, tin: &str) -> Value {
            json!({"account_email": email, "tin": tin, "form_type": "1601Cv2018", "period": "112026"})
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_server_from_before_mail_has_no_boxes_and_gives_the_feed_as_ever() {
            let server = server(MockOptions {
                tin_mail: TinMail::On,
                ..MockOptions::default()
            })
            .await;
            server.add_tin(EMAIL, "123456788", TinState::Approved);
            let app = client(&server.url(), &server.app_token(EMAIL));
            insert_confirmation(&server.url(), a_letter(EMAIL, "123456788")).await;

            assert_eq!(app.mail_boxes().await.unwrap(), None);
            let page = app
                .bir_confirmations(None, Some("another row"))
                .await
                .unwrap();
            assert_eq!(page.confirmations.len(), 1);
            assert!(!page.confirmations[0].is_new);
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn who_mail_is_on_for() {
            const STAFF: &str = "staff@example.test";
            const PRACTICE: &str = "review@example.test";
            let server = server(MockOptions {
                mail: true,
                staff: vec![STAFF.into()],
                practice: vec![PRACTICE.into()],
                ..MockOptions::default()
            })
            .await;
            for (setting, on_for) in [
                (TinMail::Off, vec![]),
                (TinMail::Test, vec![PRACTICE]),
                (TinMail::Staff, vec![PRACTICE, STAFF]),
                (TinMail::On, vec![PRACTICE, STAFF, EMAIL]),
            ] {
                server.set_tin_mail(setting);
                for email in [PRACTICE, STAFF, EMAIL] {
                    server.add_tin(email, "123456788", TinState::Approved);
                    let mail = client(&server.url(), &server.app_token(email))
                        .mail_boxes()
                        .await
                        .unwrap();
                    let seen =
                        mail.map(|mail| (mail.boxes[0].tin.clone(), mail.boxes.len(), mail.unread));
                    // A practice account has its test TIN's box alone, with three letters.
                    let (tin, letters) = if email == PRACTICE {
                        ("000-000-000", 3)
                    } else {
                        ("123-456-788", 0)
                    };
                    let on = seen.map(|(seen, boxes, unread)| (seen, boxes, unread.unwrap().len()));
                    let expected = on_for
                        .contains(&email)
                        .then(|| (tin.to_owned(), 1, letters));
                    assert_eq!(on, expected, "{setting:?} {email}");
                }
            }
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn the_app_gets_the_made_up_mail_and_a_restart_keeps_what_was_read() {
            use crate::confirmation_sync::{
                AccountConfirmationSyncCause, sync_account_confirmations_with,
            };
            let folder = tempfile::tempdir().unwrap();
            let options = || MockOptions {
                mail: true,
                tin_mail: TinMail::On,
                mail_demo: Some(EMAIL.into()),
                state_dir: Some(folder.path().to_path_buf()),
                ..MockOptions::default()
            };
            let first = server(options()).await;
            let app = client(&first.url(), &first.app_token(EMAIL));
            let boxes = app.mail_boxes().await.unwrap().unwrap().boxes;
            let seen: Vec<_> = boxes
                .iter()
                .map(|one| {
                    let branches: Vec<_> = (one.branches.iter())
                        .map(|branch| (branch.label.as_str(), branch.access.as_str()))
                        .collect();
                    (one.tin.as_str(), one.name.as_str(), one.test, branches)
                })
                .collect();
            let head = "Head office";
            assert_eq!(
                seen,
                [
                    (
                        "000-123-453",
                        "Santos Bakery",
                        false,
                        vec![(head, "own"), ("Cebu branch", "own")]
                    ),
                    ("000-000-000", "TEST TIN", true, vec![(head, "own")]),
                    ("000-123-461", "Reyes Hardware", false, vec![(head, "lent")]),
                ]
            );

            let db = Arc::new(Mutex::new(
                crate::db::Database::open_in_memory_for_tests().unwrap(),
            ));
            sync_account_confirmations_with(
                &app,
                &first.url(),
                "account",
                db.clone(),
                AccountConfirmationSyncCause::Mail,
                None,
            )
            .await;
            let letters = db
                .lock()
                .unwrap()
                .mail_contents(&first.url(), "account", chrono::Utc::now())
                .unwrap()
                .letters;
            assert_eq!(letters.len(), 10);
            let new: Vec<String> = (letters.iter())
                .filter(|letter| letter.is_new)
                .map(|letter| letter.id.clone())
                .collect();
            assert_eq!(new.len(), 4);
            assert!(letters[0].test);
            assert_eq!(letters[0].id, "c0a80001-0000-4000-8000-000000000001");
            let mail = app.bir_confirmation_raw(&letters[0].id).await.unwrap();
            let mail = String::from_utf8(mail).unwrap();
            assert!(mail.contains("The BIR did not send it."), "{mail}");
            assert!(mail.contains(letters[0].file_name.as_deref().unwrap()));

            app.mark_mail_read(&new).await.unwrap();
            drop(first);
            let second = server(options()).await;
            let app = client(&second.url(), &second.app_token(EMAIL));
            let mail = app.mail_boxes().await.unwrap().unwrap();
            assert_eq!((mail.unread, mail.boxes), (Some(vec![]), boxes));
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn lent_mail_is_there_as_long_as_it_is_lent() {
            const OWNER: &str = "owner@example.test";
            const TIN: &str = "123-456-788-00000";
            let server = server(MockOptions {
                mail: true,
                tin_mail: TinMail::On,
                lend_mail: vec![(
                    OWNER.into(),
                    "123-456-788".into(),
                    "00000".into(),
                    EMAIL.into(),
                )],
                ..MockOptions::default()
            })
            .await;
            server.add_tin(OWNER, TIN, TinState::Approved);
            let mut stored = Vec::new();
            for (sender, seconds) in [(EMAIL, 60), (OWNER, -3600)] {
                let mut letter = a_letter(OWNER, TIN);
                letter["ticket"] = json!("the-ticket");
                letter["ticket_account_email"] = json!(sender);
                letter["stored_at"] = json!(unix_now() + seconds);
                let inserted = insert_confirmation(&server.url(), letter).await;
                stored.push(inserted["confirmation"]["id"].as_str().unwrap().to_owned());
            }

            let app = client(&server.url(), &server.app_token(EMAIL));
            let mail = app.mail_boxes().await.unwrap().unwrap();
            assert_eq!(mail.boxes[0].tin, "123-456-788");
            // A letter from before the mail was lent is not new.
            assert_eq!(mail.unread, Some(vec![stored[0].clone()]));
            let row = &mail.boxes[0].branches[0];
            let letters = app
                .bir_confirmations(None, Some(&row.profile_id))
                .await
                .unwrap()
                .confirmations;
            let seen: Vec<_> = letters
                .iter()
                .map(|letter| {
                    (
                        letter.access,
                        letter.ticket.as_deref(),
                        letter.sent_through_share,
                    )
                })
                .collect();
            let lent = bir_submit::MailAccess::Lent;
            assert_eq!(
                seen,
                [(lent, Some("the-ticket"), false), (lent, None, false)]
            );

            app.test_sharing(TIN, "mail", "off").await.unwrap();
            assert_eq!(app.mail_boxes().await.unwrap().unwrap().boxes, []);
            assert!(app.bir_confirmation(&stored[0]).await.is_err());
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_test_letter_is_for_a_test_tin_and_an_older_app_never_gets_it() {
            let server = server(MockOptions {
                mail: true,
                tin_mail: TinMail::On,
                ..MockOptions::default()
            })
            .await;
            let token = server.app_token(EMAIL);
            let app = client(&server.url(), &token);
            let lab = format!("{}/lab/bir-confirmations", server.url());
            let mut wrong = a_letter(EMAIL, "123456788");
            wrong["test"] = json!(true);
            let (status, _, _) = raw(reqwest::Method::POST, &lab, &token, Some(wrong)).await;
            assert_eq!(status, 400);

            let typed = data_encoding::BASE64.encode(b"Subject: Hello\r\n\r\nDoes this arrive?");
            insert_confirmation(
                &server.url(),
                json!({"account_email": EMAIL, "tin": "000000000", "test": true, "raw_base64": typed}),
            )
            .await;
            let letters = app
                .bir_confirmations(None, None)
                .await
                .unwrap()
                .confirmations;
            assert_eq!(letters.len(), 1);
            assert!(letters[0].test && letters[0].form_type.is_none());
            let feed = format!("{}/api/bir-confirmations", server.url());
            let (_, _, older) = raw(reqwest::Method::GET, &feed, &token, None).await;
            assert_eq!(older["confirmations"], json!([]));
        }
    }
}
