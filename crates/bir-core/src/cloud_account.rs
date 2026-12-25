//! Sign-in against buwiz-server for the desktop app.
//!
//! The server already issues first-party tokens through the device-code flow
//! (`POST /auth/device/start`, approval in the browser at `/login/device`,
//! `POST /auth/device/poll`) and refreshes them at `POST /oauth/token`.
//! This module speaks that contract. It does not file returns and it does
//! not read taxpayer records. A network failure leaves any saved session in
//! place so the app can keep preparing returns on this computer.
//!
//! The saved account is also what `bir-mcp` reads. There is one keychain
//! entry and one private file. `bir-mcp` does not keep a second sign-in.
//! On Android and on iPhone and iPad there is no keychain entry: the private
//! file alone holds the sign-in, in the app's own folder (on iOS excluded
//! from backups and protected "complete until first user authentication").

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

/// Production API. A debug build uses [`DEV_SERVER_URL`] when neither the
/// compile-time nor the runtime `BUWIZ_SERVER_URL` is set. Not a secret.
pub const PRODUCTION_SERVER_URL: &str = "https://api.buwiz.com";
/// Browser origin for account pages in a release build. The API stays on
/// [`PRODUCTION_SERVER_URL`]. Not a secret.
pub const PRODUCTION_ACCOUNT_URL: &str = "https://account.buwiz.com";
/// API and account origin for a debug build when no URL was configured.
pub const DEV_SERVER_URL: &str = "http://localhost:3008";
pub const DESKTOP_CLIENT_ID: &str = "buwiz-desktop";
pub const ENV_SERVER_URL: &str = "BUWIZ_SERVER_URL";
pub const ENV_ACCOUNT_URL: &str = "BUWIZ_ACCOUNT_URL";
/// OS keychain service for the desktop refresh token. `bir-mcp` uses this
/// same entry.
pub const KEYRING_SERVICE: &str = "com.buwiz.bir";
/// OS keychain account for [`KEYRING_SERVICE`].
pub const KEYRING_ACCOUNT: &str = "desktop-refresh";
/// Overrides the private account file. The default sits next to the database.
pub const ENV_ACCOUNT_FILE: &str = "BUWIZ_CLOUD_ACCOUNT_FILE";
const ACCOUNT_FILE_NAME: &str = "buwiz-cloud-account.json";

const USER_AGENT: &str = "buwiz-desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlSource {
    /// Process environment, for a dev or test run.
    Environment,
    /// `option_env!` baked in when this binary was compiled.
    Build,
    /// Debug or release fallback. No URL was configured.
    Default,
}

impl UrlSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Environment => "env",
            Self::Build => "build",
            Self::Default => "default",
        }
    }
}

/// Which fallback a binary uses when no URL was configured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildProfile {
    Debug,
    Release,
}

pub fn active_build_profile() -> BuildProfile {
    if cfg!(debug_assertions) {
        BuildProfile::Debug
    } else {
        BuildProfile::Release
    }
}

pub fn profile_server_url(profile: BuildProfile) -> &'static str {
    match profile {
        BuildProfile::Debug => DEV_SERVER_URL,
        BuildProfile::Release => PRODUCTION_SERVER_URL,
    }
}

pub fn profile_account_url(profile: BuildProfile) -> &'static str {
    match profile {
        BuildProfile::Debug => DEV_SERVER_URL,
        BuildProfile::Release => PRODUCTION_ACCOUNT_URL,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedServer {
    pub url: String,
    pub source: UrlSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerUrlError {
    Empty,
    UnsupportedScheme,
    HasCredentials,
    HasPath,
    HasQuery,
    Invalid,
    /// Plain `http://` to a host that is not this computer: the sign-in code and the tokens would cross the
    /// network unencrypted.
    PlainHttp,
}

impl std::fmt::Display for ServerUrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "The Buwiz server address is empty."),
            Self::UnsupportedScheme => {
                write!(f, "The server address must start with https:// or http://.")
            }
            Self::HasCredentials => write!(
                f,
                "The server address cannot include a username or password."
            ),
            Self::HasPath => write!(f, "The server address is only the origin, with no path."),
            Self::HasQuery => write!(
                f,
                "The server address cannot include a query or a fragment."
            ),
            Self::Invalid => write!(f, "That server address is not a valid URL."),
            Self::PlainHttp => write!(
                f,
                "The server address must start with https://. Plain http:// is only for a server on this computer."
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudError {
    Network(String),
    InvalidGrant,
    TimedOut,
    /// The person stopped the wait (Cancel). Not a failure: nothing is shown for it.
    Cancelled,
    Server {
        description: String,
    },
    Unexpected(String),
    Url(ServerUrlError),
}

impl std::fmt::Display for CloudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(message) => write!(
                f,
                "The Buwiz server is unreachable ({message}). Filing on this computer still works."
            ),
            Self::InvalidGrant => write!(f, "This sign-in is no longer valid. Sign in again."),
            Self::TimedOut => write!(
                f,
                "The sign-in code expired before it was approved. Press Sign in again for a new code."
            ),
            Self::Cancelled => write!(f, "Sign-in was cancelled."),
            Self::Server { description } => write!(f, "{description}"),
            Self::Unexpected(message) => write!(f, "{message}"),
            Self::Url(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CloudError {}

#[derive(Clone, PartialEq, Eq)]
pub struct AccountSecrets {
    pub server_url: String,
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at_unix: i64,
    pub user_id: String,
    pub email: Option<String>,
    pub offline: bool,
    /// The app-store reviewers' login: every send is a dry run.
    pub practice: bool,
}

impl std::fmt::Debug for AccountSecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountSecrets")
            .field("server_url", &self.server_url)
            .field("user_id", &self.user_id)
            .field("email", &self.email)
            .field("offline", &self.offline)
            .field("practice", &self.practice)
            .field("access_expires_at_unix", &self.access_expires_at_unix)
            .field("access_token", &"<redacted>")
            .field("refresh_token", &"<redacted>")
            .finish()
    }
}

/// What Settings shows. Tokens never appear here.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct AccountStatus {
    pub server_url: String,
    pub server_url_source: String,
    pub signed_in: bool,
    pub email: Option<String>,
    pub user_id: Option<String>,
    pub offline: bool,
    pub practice: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceChallenge {
    pub server_url: String,
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: String,
    pub interval: Duration,
    pub expires_at_unix: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
}

#[derive(Clone)]
pub struct HttpRequest {
    pub method: &'static str,
    pub url: String,
    pub content_type: &'static str,
    pub bearer: Option<String>,
    pub body: String,
}

/// Never prints the bearer token or the body (a form body can carry a refresh token or a code).
impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("content_type", &self.content_type)
            .field("bearer", &self.bearer.as_ref().map(|_| "<redacted>"))
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

pub trait Http {
    fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError>;
}

/// Test seam for the process-wide token source: a host test that pins the account server for
/// the refresh verb must pin the submission worker's token flight too, or the worker can win
/// the single flight against the real network and answer Offline for a server the test rejected.
#[cfg(any(test, feature = "test-support"))]
type TestAccessTokenHttpFactory = Box<dyn Fn() -> Box<dyn Http + Send> + Send>;

#[cfg(any(test, feature = "test-support"))]
static TEST_ACCESS_TOKEN_HTTP: std::sync::Mutex<Option<TestAccessTokenHttpFactory>> =
    std::sync::Mutex::new(None);

#[cfg(any(test, feature = "test-support"))]
pub fn set_access_token_http_for_test(
    factory: Option<Box<dyn Fn() -> Box<dyn Http + Send> + Send>>,
) {
    *TEST_ACCESS_TOKEN_HTTP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = factory;
}

pub(crate) fn access_token_http() -> Box<dyn Http + Send> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(factory) = TEST_ACCESS_TOKEN_HTTP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        return factory();
    }
    Box::new(BlockingHttp::new())
}

pub enum SessionUpdate {
    Online(AccountSecrets),
    Offline(AccountSecrets),
    SignedOut,
}

/// What the shell should do with the filing UI after a refresh attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshOutcome {
    Online,
    Offline,
    Revoked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateDecision {
    Open {
        offline: bool,
    },
    /// `clear_secrets` is set when the server rejected the refresh token.
    /// A network failure keeps the token so the next launch can try again.
    Closed {
        clear_secrets: bool,
    },
}

/// Which browser page the desktop opens for a device code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountBrowser {
    SignIn,
    /// The server's signup path. `/signup` redirects to the real form.
    CreateAccount,
}

/// Saved session. Serialized only into the private token store.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredAccount {
    pub server_url: String,
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_at_unix: i64,
    pub user_id: String,
    pub email: Option<String>,
    #[serde(default)]
    pub offline: bool,
    /// Unix time of the last refresh the server accepted. `0` means this
    /// install has not recorded one. An unreachable server still opens the
    /// app; only sign-out or an explicit rejection closes it.
    #[serde(default)]
    pub last_refresh_unix: i64,
    /// Kept so an offline launch stays a dry run. A session saved before this
    /// field existed loads as `false` until the next online refresh.
    #[serde(default)]
    pub practice: bool,
    /// Unix time when a successful `/me` answer last confirmed `practice`.
    /// Token rotation and offline paths never renew it: they are not account-status proof.
    #[serde(default)]
    pub practice_confirmed_at_unix: i64,
}

impl std::fmt::Debug for StoredAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_secrets().fmt(f)
    }
}

impl StoredAccount {
    pub fn to_secrets(&self) -> AccountSecrets {
        AccountSecrets {
            server_url: self.server_url.clone(),
            access_token: self.access_token.clone(),
            refresh_token: self.refresh_token.clone(),
            access_expires_at_unix: self.access_expires_at_unix,
            user_id: self.user_id.clone(),
            email: self.email.clone(),
            offline: self.offline,
            practice: self.practice,
        }
    }

    pub fn from_secrets(secrets: &AccountSecrets) -> Self {
        Self {
            server_url: secrets.server_url.clone(),
            access_token: secrets.access_token.clone(),
            refresh_token: secrets.refresh_token.clone(),
            access_expires_at_unix: secrets.access_expires_at_unix,
            user_id: secrets.user_id.clone(),
            email: secrets.email.clone(),
            offline: secrets.offline,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: secrets.practice,
        }
    }

    pub fn encode(&self) -> Result<String, CloudError> {
        serde_json::to_string(self)
            .map_err(|_| CloudError::Unexpected("could not store the Buwiz account".into()))
    }

    pub fn decode(raw: &str) -> Result<Self, CloudError> {
        let stored: Self = serde_json::from_str(raw).map_err(|_| {
            CloudError::Unexpected("the saved Buwiz account could not be read".into())
        })?;
        if stored.access_token.is_empty()
            || stored.refresh_token.is_empty()
            || stored.server_url.is_empty()
        {
            return Err(CloudError::Unexpected(
                "the saved Buwiz account is incomplete".into(),
            ));
        }
        Ok(stored)
    }
}

/// What to do with a saved session after one refresh attempt.
///
/// An unreachable server stays open. The gate returns only when the person
/// signs out, or when the server is reachable and rejects the token.
pub fn gate_after_refresh(outcome: RefreshOutcome) -> GateDecision {
    match outcome {
        RefreshOutcome::Online => GateDecision::Open { offline: false },
        RefreshOutcome::Revoked => GateDecision::Closed {
            clear_secrets: true,
        },
        RefreshOutcome::Offline => GateDecision::Open { offline: true },
    }
}

/// Browser URL for this device code. `account_origin` is the account site
/// (`https://account.buwiz.com` in a release build), not necessarily the API.
/// `next` is the approval page, so signup and sign-in both land back on the
/// same device flow.
pub fn account_browser_url(account_origin: &str, entry: AccountBrowser, user_code: &str) -> String {
    let next = format!("/device?user_code={user_code}");
    let page = match entry {
        AccountBrowser::SignIn => "login",
        AccountBrowser::CreateAccount => "signup",
    };
    format!(
        "{}/{page}?next={}",
        account_origin.trim_end_matches('/'),
        urlencoding::encode(&next)
    )
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// API origin. `runtime` is the process's `BUWIZ_SERVER_URL` as [`crate::config::var`] reads it (the
/// environment, or an Android development build's baked list).
/// `compiled` is `option_env!("BUWIZ_SERVER_URL")`. A runtime value wins.
/// Neither is a secret, and neither is something the person at the keyboard types.
pub fn resolve_server_url(
    runtime: Option<&str>,
    compiled: Option<&str>,
    profile: BuildProfile,
) -> Result<ResolvedServer, ServerUrlError> {
    resolve_origin(runtime, compiled, profile_server_url(profile))
}

/// Account-site origin. Same precedence as [`resolve_server_url`], with
/// `BUWIZ_ACCOUNT_URL`. Release builds open `https://account.buwiz.com`.
pub fn resolve_account_url(
    runtime: Option<&str>,
    compiled: Option<&str>,
    profile: BuildProfile,
) -> Result<ResolvedServer, ServerUrlError> {
    resolve_origin(runtime, compiled, profile_account_url(profile))
}

/// The API origin for this process.
pub fn configured_server() -> Result<ResolvedServer, ServerUrlError> {
    let runtime = crate::config::var(ENV_SERVER_URL).ok();
    resolve_server_url(
        runtime.as_deref(),
        option_env!("BUWIZ_SERVER_URL"),
        active_build_profile(),
    )
}

/// Where the browser opens login and signup.
pub fn configured_account() -> Result<ResolvedServer, ServerUrlError> {
    let runtime = crate::config::var(ENV_ACCOUNT_URL).ok();
    resolve_account_url(
        runtime.as_deref(),
        option_env!("BUWIZ_ACCOUNT_URL"),
        active_build_profile(),
    )
}

fn resolve_origin(
    runtime: Option<&str>,
    compiled: Option<&str>,
    fallback: &str,
) -> Result<ResolvedServer, ServerUrlError> {
    if let Some(value) = nonempty(runtime) {
        return Ok(ResolvedServer {
            url: normalize_server_url(value)?,
            source: UrlSource::Environment,
        });
    }
    if let Some(value) = nonempty(compiled) {
        return Ok(ResolvedServer {
            url: normalize_server_url(value)?,
            source: UrlSource::Build,
        });
    }
    Ok(ResolvedServer {
        url: fallback.to_owned(),
        source: UrlSource::Default,
    })
}

pub fn normalize_server_url(raw: &str) -> Result<String, ServerUrlError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(ServerUrlError::Empty);
    }
    let url = reqwest::Url::parse(raw).map_err(|_| ServerUrlError::Invalid)?;
    match url.scheme() {
        "https" | "http" => {}
        _ => return Err(ServerUrlError::UnsupportedScheme),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ServerUrlError::HasCredentials);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(ServerUrlError::HasQuery);
    }
    let path = url.path();
    if path != "/" && !path.is_empty() {
        return Err(ServerUrlError::HasPath);
    }
    let host = url
        .host_str()
        .ok_or(ServerUrlError::Invalid)?
        .trim_matches(|character| character == '[' || character == ']');
    // The sign-in code and the tokens travel to this address. Unencrypted, only to this computer itself (a local
    // development or mock server); to anywhere else it must be https, in every build.
    if url.scheme() == "http" && !this_computer(host) {
        return Err(ServerUrlError::PlainHttp);
    }
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let mut out = format!("{}://{host}", url.scheme());
    if let Some(port) = url.port() {
        out.push(':');
        out.push_str(&port.to_string());
    }
    Ok(out)
}

/// `host` (no brackets) is this computer: `localhost` or a loopback address.
fn this_computer(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

pub fn status_from(resolved: &ResolvedServer, secrets: Option<&AccountSecrets>) -> AccountStatus {
    let Some(secrets) = secrets.filter(|secrets| secrets.server_url == resolved.url) else {
        return AccountStatus {
            server_url: resolved.url.clone(),
            server_url_source: resolved.source.as_str().to_owned(),
            signed_in: false,
            email: None,
            user_id: None,
            offline: false,
            practice: false,
            detail: "Not signed in.".into(),
        };
    };
    let who = secrets
        .email
        .clone()
        .filter(|email| !email.is_empty())
        .unwrap_or_else(|| secrets.user_id.clone());
    let detail = if secrets.offline {
        format!("Offline. Still signed in as {who}. Filing on this computer still works.")
    } else {
        format!("Signed in as {who}.")
    };
    AccountStatus {
        server_url: resolved.url.clone(),
        server_url_source: resolved.source.as_str().to_owned(),
        signed_in: true,
        email: secrets.email.clone(),
        user_id: Some(secrets.user_id.clone()),
        offline: secrets.offline,
        practice: secrets.practice,
        detail,
    }
}

/// Starts the browser's device flow. `install_id` ([`crate::install_id`]) is sent from this first request.
pub fn start_device(
    http: &mut dyn Http,
    server_url: &str,
    now_unix: i64,
    install_id: &str,
) -> Result<DeviceChallenge, CloudError> {
    let response = http.exchange(&HttpRequest {
        method: "POST",
        url: format!("{server_url}/auth/device/start"),
        content_type: "application/json",
        bearer: None,
        body: json!({ "client_id": DESKTOP_CLIENT_ID, "install_id": install_id }).to_string(),
    })?;
    let value = expect_json(response.status, &response.body)?;
    if !(200..300).contains(&response.status) {
        return Err(error_from_json(response.status, &value));
    }
    let device_code = required_str(&value, "device_code")?;
    let user_code = required_str(&value, "user_code")?;
    let verification_uri = required_str(&value, "verification_uri")?;
    let complete = value
        .get("verification_uri_complete")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{verification_uri}?user_code={user_code}"));
    let expires_in = json_i64(&value, "expires_in").unwrap_or(900).max(1);
    let interval = json_i64(&value, "interval").unwrap_or(5).max(1);
    Ok(DeviceChallenge {
        server_url: server_url.to_owned(),
        device_code,
        user_code,
        verification_uri,
        verification_uri_complete: complete,
        interval: Duration::from_secs(interval as u64),
        expires_at_unix: now_unix.saturating_add(expires_in),
    })
}

enum Poll {
    Pending,
    SlowDown,
    Ready(TokenSet),
}

pub fn poll_until(
    http: &mut dyn Http,
    challenge: &DeviceChallenge,
    now: &mut dyn FnMut() -> i64,
    sleep: &mut dyn FnMut(Duration),
) -> Result<TokenSet, CloudError> {
    poll_until_stopped(http, challenge, now, sleep, &mut || false)
}

/// [`poll_until`] that the person can stop: `stopped` is asked before every
/// try, and a stopped wait ends as [`CloudError::Cancelled`]. A caller that
/// wants a prompt stop sleeps in short slices ([`sleep_unless_stopped`]).
pub fn poll_until_stopped(
    http: &mut dyn Http,
    challenge: &DeviceChallenge,
    now: &mut dyn FnMut() -> i64,
    sleep: &mut dyn FnMut(Duration),
    stopped: &mut dyn FnMut() -> bool,
) -> Result<TokenSet, CloudError> {
    // 900s / 1s, with room for slow_down. A frozen clock still stops.
    for _ in 0..1000 {
        if stopped() {
            return Err(CloudError::Cancelled);
        }
        if now() >= challenge.expires_at_unix {
            return Err(CloudError::TimedOut);
        }
        match poll_device(http, challenge) {
            Ok(Poll::Ready(tokens)) => return Ok(tokens),
            Ok(Poll::Pending) => sleep(challenge.interval),
            Ok(Poll::SlowDown) => sleep(challenge.interval.saturating_mul(2)),
            Err(CloudError::Network(_)) => sleep(challenge.interval),
            Err(error) => return Err(error),
        }
    }
    Err(CloudError::TimedOut)
}

/// Sleeps `total` in pieces of at most `slice`, and stops early once
/// `stopped` says so: a Cancel is answered within one slice.
pub fn sleep_unless_stopped(
    total: Duration,
    slice: Duration,
    stopped: &mut dyn FnMut() -> bool,
    sleep: &mut dyn FnMut(Duration),
) {
    let mut left = total;
    while !left.is_zero() && !stopped() {
        let piece = left.min(slice);
        sleep(piece);
        left = left.saturating_sub(piece);
    }
}

/// The approval page's address as a person reads and types it: no scheme,
/// no trailing slash (`account.buwiz.com/device`, `localhost:3008/device`).
pub fn short_address(uri: &str) -> String {
    let trimmed = uri.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    rest.trim_end_matches('/').to_owned()
}

fn poll_device(http: &mut dyn Http, challenge: &DeviceChallenge) -> Result<Poll, CloudError> {
    let response = http.exchange(&HttpRequest {
        method: "POST",
        url: format!("{}/auth/device/poll", challenge.server_url),
        content_type: "application/json",
        bearer: None,
        body: json!({
            "client_id": DESKTOP_CLIENT_ID,
            "device_code": challenge.device_code,
        })
        .to_string(),
    })?;
    interpret_token_response(response.status, &response.body, true)
}

pub fn refresh_tokens(
    http: &mut dyn Http,
    server_url: &str,
    refresh_token: &str,
) -> Result<TokenSet, CloudError> {
    let body = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        urlencoding::encode(refresh_token),
        DESKTOP_CLIENT_ID
    );
    let response = http.exchange(&HttpRequest {
        method: "POST",
        url: format!("{server_url}/oauth/token"),
        content_type: "application/x-www-form-urlencoded",
        bearer: None,
        body,
    })?;
    match interpret_token_response(response.status, &response.body, false)? {
        Poll::Ready(mut tokens) => {
            if tokens.refresh_token.is_empty() {
                tokens.refresh_token = refresh_token.to_owned();
            }
            Ok(tokens)
        }
        Poll::Pending | Poll::SlowDown => Err(CloudError::Unexpected(
            "the server has not finished refreshing the sign-in".into(),
        )),
    }
}

/// `GET /me`: user id, email, and whether this is a practice account. An
/// older server omits `practice`; anything but `true` means a real account.
fn load_profile_answer(
    http: &mut dyn Http,
    server_url: &str,
    access_token: &str,
) -> Result<(String, Option<String>, Option<bool>), CloudError> {
    let response = http.exchange(&HttpRequest {
        method: "GET",
        url: format!("{server_url}/me"),
        content_type: "application/json",
        bearer: Some(access_token.to_owned()),
        body: String::new(),
    })?;
    if response.status == 401 || response.status == 403 {
        return Err(CloudError::InvalidGrant);
    }
    let value = expect_json(response.status, &response.body)?;
    if !(200..300).contains(&response.status) {
        return Err(error_from_json(response.status, &value));
    }
    let user_id = required_str(&value, "user_id")?;
    let email = value
        .get("email")
        .and_then(Value::as_str)
        .filter(|email| !email.is_empty())
        .map(str::to_owned);
    let practice = value.get("practice").and_then(Value::as_bool);
    Ok((user_id, email, practice))
}

/// The profile's practice bit, when this account server answers one. Older servers without the
/// bit keep their previous ordinary meaning here; callers that cannot accept that ambiguity decide
/// their own fail-closed answer.
pub fn load_profile_with_practice_presence(
    http: &mut dyn Http,
    server_url: &str,
    access_token: &str,
) -> Result<(String, Option<String>, Option<bool>), CloudError> {
    load_profile_answer(http, server_url, access_token)
}

pub fn load_profile(
    http: &mut dyn Http,
    server_url: &str,
    access_token: &str,
) -> Result<(String, Option<String>, bool), CloudError> {
    let (user_id, email, practice) = load_profile_answer(http, server_url, access_token)?;
    Ok((user_id, email, practice.unwrap_or(false)))
}

/// Keep the access token fresh. A network failure keeps the previous tokens
/// and marks the session offline. An invalid refresh token signs the session out.
pub fn refresh_session(
    http: &mut dyn Http,
    secrets: &AccountSecrets,
    now_unix: i64,
) -> Result<SessionUpdate, CloudError> {
    let access_still_valid = secrets.access_expires_at_unix > now_unix.saturating_add(30);
    if access_still_valid {
        match load_profile(http, &secrets.server_url, &secrets.access_token) {
            Ok((user_id, email, practice)) => {
                let mut next = secrets.clone();
                next.user_id = user_id;
                next.email = email;
                next.offline = false;
                next.practice = practice;
                return Ok(SessionUpdate::Online(next));
            }
            Err(CloudError::Network(message)) => {
                let mut next = secrets.clone();
                next.offline = true;
                let _ = message;
                return Ok(SessionUpdate::Offline(next));
            }
            Err(CloudError::InvalidGrant) => {}
            Err(error) => return Err(error),
        }
    }
    match refresh_tokens(http, &secrets.server_url, &secrets.refresh_token) {
        Ok(tokens) => {
            let (user_id, email, practice) =
                match load_profile(http, &secrets.server_url, &tokens.access_token) {
                    Ok(profile) => profile,
                    Err(CloudError::Network(_)) => {
                        let mut next = secrets.clone();
                        next.access_token = tokens.access_token;
                        next.refresh_token = tokens.refresh_token;
                        next.access_expires_at_unix =
                            now_unix.saturating_add(tokens.expires_in.max(1));
                        next.offline = true;
                        return Ok(SessionUpdate::Offline(next));
                    }
                    Err(CloudError::InvalidGrant) => return Ok(SessionUpdate::SignedOut),
                    Err(error) => return Err(error),
                };
            Ok(SessionUpdate::Online(AccountSecrets {
                server_url: secrets.server_url.clone(),
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                access_expires_at_unix: now_unix.saturating_add(tokens.expires_in.max(1)),
                user_id,
                email,
                offline: false,
                practice,
            }))
        }
        Err(CloudError::Network(_)) => {
            let mut next = secrets.clone();
            next.offline = true;
            Ok(SessionUpdate::Offline(next))
        }
        Err(CloudError::InvalidGrant) => Ok(SessionUpdate::SignedOut),
        Err(error) => Err(error),
    }
}

/// Best-effort revocation. Local sign-out still proceeds when this fails.
pub fn revoke_session(http: &mut dyn Http, secrets: &AccountSecrets) {
    let _ = send_logout(http, &secrets.server_url, &secrets.access_token);
}

/// `POST /api/auth/logout` with `access_token`: the HTTP status the server answered. It needs nothing else of
/// the sign-in, so a caller that sends it later keeps only the address and that one token.
pub fn send_logout(
    http: &mut dyn Http,
    server_url: &str,
    access_token: &str,
) -> Result<u16, CloudError> {
    http.exchange(&HttpRequest {
        method: "POST",
        url: format!("{server_url}/api/auth/logout"),
        content_type: "application/json",
        bearer: Some(access_token.to_owned()),
        body: "{}".into(),
    })
    .map(|response| response.status)
}

/// Opens the account site in the system browser. On a phone the app's
/// registered opener does it ([`crate::platform::set_url_opener`]), and only
/// for an address [`crate::platform::browser_url_allowed`] accepts: the
/// `open` crate starts a helper program there (`xdg-open` on Android,
/// `uiopen` on iOS), which a phone app has none of and may not start.
pub fn open_browser(url: &str) -> Result<(), String> {
    if let Some(open) = crate::platform::url_opener() {
        if !crate::platform::browser_url_allowed(url) {
            return Err(format!("This address is not opened in the browser: {url}"));
        }
        return open(url);
    }
    if cfg!(any(target_os = "ios", target_os = "android")) {
        return Err("This app cannot open the browser here.".into());
    }
    open::that(url).map_err(|error| error.to_string())
}

/// Test instrumentation: how many times the stored account was read from the disk or keychain,
/// so the owner cache's tests can prove a read never happened.
#[cfg(any(test, feature = "test-support"))]
static STORED_ACCOUNT_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many stored-account loads this process ran.
#[cfg(any(test, feature = "test-support"))]
pub fn stored_account_loads() -> u64 {
    STORED_ACCOUNT_LOADS.load(std::sync::atomic::Ordering::SeqCst)
}

/// Load the desktop account exactly as it is stored. The keychain wins when it holds a complete
/// record. Otherwise the private file is used. `Ok(None)` means signed out.
fn load_stored_account_raw() -> Result<Option<StoredAccount>, CloudError> {
    #[cfg(any(test, feature = "test-support"))]
    STORED_ACCOUNT_LOADS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Some(raw) = keyring_load() {
        if raw.trim() == SIGNED_OUT_SENTINEL.trim() {
            return Ok(None);
        }
        if let Ok(stored) = StoredAccount::decode(&raw) {
            return Ok(Some(stored));
        }
    }
    let path = account_file_path();
    // #4: try_exists, not exists() — a stat ERROR (EACCES, EIO) is a read error, never
    // "nobody"; exists() would read it as nobody and the daemon would exit for an error.
    let exists = path.try_exists().map_err(|error| {
        CloudError::Unexpected(format!("could not read the saved Buwiz account ({error})"))
    })?;
    if !exists {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        CloudError::Unexpected(format!("could not read the saved Buwiz account ({error})"))
    })?;
    // A definite nobody is the file ABSENT (handled above) or the explicit sign-out
    // sentinel. Anything else unreadable — zero bytes included — is a READ ERROR, never
    // nobody: a torn read of the in-place fallback is exactly 0 bytes.
    if raw.trim() == SIGNED_OUT_SENTINEL.trim() {
        return Ok(None);
    }
    StoredAccount::decode(&raw).map(Some)
}

/// One credential the server revoked but this device could not remove. The token itself is never
/// written: only its SHA-256 digest, the owner key and the revocation mark. The file blocks reuse of
/// exactly that credential after a crash or restart; a newer sign-in has another credential and opens.
#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
struct RevokedCredential {
    origin: String,
    user_id: String,
    credential_sha256: String,
}

fn revoked_file_path() -> PathBuf {
    let mut path = account_file_path().as_os_str().to_os_string();
    path.push(".revoked.json");
    PathBuf::from(path)
}

fn credential_sha256(credential: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(credential.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn revoked_credentials() -> Result<Vec<RevokedCredential>, CloudError> {
    let path = revoked_file_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        CloudError::Unexpected(format!(
            "could not read the revoked Buwiz sign-in marks ({error})"
        ))
    })?;
    serde_json::from_str(&raw).map_err(|error| {
        CloudError::Unexpected(format!(
            "could not read the revoked Buwiz sign-in marks ({error})"
        ))
    })
}

fn write_revoked_credentials(credentials: &[RevokedCredential]) -> Result<(), CloudError> {
    let path = revoked_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CloudError::Unexpected(format!(
                "could not keep the revoked Buwiz sign-in mark ({error})"
            ))
        })?;
    }
    let raw = serde_json::to_string_pretty(credentials).map_err(|error| {
        CloudError::Unexpected(format!(
            "could not keep the revoked Buwiz sign-in mark ({error})"
        ))
    })?;
    let mut temp_name = path.as_os_str().to_os_string();
    temp_name.push(format!(".write-{}", std::process::id()));
    let temp = std::path::PathBuf::from(temp_name);
    let written = (|| -> Result<(), CloudError> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temp)
            .map_err(|error| {
                CloudError::Unexpected(format!(
                    "could not keep the revoked Buwiz sign-in mark ({error})"
                ))
            })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(raw.as_bytes()).map_err(|error| {
            CloudError::Unexpected(format!(
                "could not keep the revoked Buwiz sign-in mark ({error})"
            ))
        })?;
        let _ = file.sync_all();
        drop(file);
        std::fs::rename(&temp, &path).map_err(|error| {
            CloudError::Unexpected(format!(
                "could not keep the revoked Buwiz sign-in mark ({error})"
            ))
        })?;
        #[cfg(unix)]
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && let Ok(folder) = std::fs::File::open(folder)
        {
            let _ = folder.sync_all();
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written?;
    invalidate_shared_cache();
    Ok(())
}

fn clear_revoked_credentials() {
    let _ = std::fs::remove_file(revoked_file_path());
    invalidate_shared_cache();
}

/// Persist that `(origin, user_id)`'s credential was revoked at the server. No part of the
/// credential is written. A stored sign-in matching the mark never answers as a sign-in again.
pub fn remember_revoked_sign_in(
    origin: &str,
    user_id: &str,
    credential: &str,
) -> Result<(), CloudError> {
    let mark = RevokedCredential {
        origin: origin.to_owned(),
        user_id: user_id.to_owned(),
        credential_sha256: credential_sha256(credential),
    };
    let mut credentials = revoked_credentials()?;
    if !credentials.contains(&mark) {
        credentials.push(mark);
    }
    write_revoked_credentials(&credentials)
}

fn is_marked_revoked(stored: &StoredAccount) -> Result<bool, CloudError> {
    let origin =
        crate::rooms::room_origin(&stored.server_url).unwrap_or_else(|_| stored.server_url.clone());
    let credential = credential_sha256(&stored.refresh_token);
    Ok(revoked_credentials()?.iter().any(|mark| {
        mark.origin == origin
            && mark.user_id == stored.user_id
            && mark.credential_sha256 == credential
    }))
}

/// Load the desktop account. `Ok(None)` means signed out — including a credential with a
/// persisted revoked mark, which must never reopen a room even though its file could not be removed.
pub fn load_stored_account() -> Result<Option<StoredAccount>, CloudError> {
    let stored = load_stored_account_raw()?;
    match stored {
        Some(stored) if is_marked_revoked(&stored)? => Ok(None),
        stored => Ok(stored),
    }
}

/// The stored sign-in for a process that re-reads it per unit of work (the headless daemon's
/// per-batch check, #4): the read holds the account-session lock the save writes under, so a
/// same-owner refresh is never read back in its write window; and a file whose CONTENT has not
/// changed answers from memory — no keychain call per batch.
///
/// The cache key is the file's content hash with a bounded life, never its modification time:
/// content comparison is exact on every filesystem, FAT timestamps and network shares
/// included. A keychain-only sign-in is cache-shaped too (absent file, key None), so its
/// stale answer could outlive a sign-out by the bounded life — which is why sign-out and
/// every save invalidate the cache immediately rather than depending on the key.
struct SharedEntry {
    key: Option<u64>,
    at: std::time::Instant,
    cached: Option<StoredAccount>,
}

static SHARED_CACHE: std::sync::Mutex<Option<(std::path::PathBuf, SharedEntry)>> =
    std::sync::Mutex::new(None);

/// #648: sign-out invalidates the shared read's cache immediately — otherwise a keychain-only
/// sign-in, cache-shaped the same before and after its removal, could outlive the sign-out by
/// the cache's bounded life. Every writer routes here: the cache never serves across a write.
pub(crate) fn invalidate_shared_cache() {
    *SHARED_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// #648 box 2: the cache key is the file's CONTENT, never its stat — size, mtime and ctime
/// play no part, so no filesystem's timestamp granularity or missing inode can hide a change.
fn content_cache_key(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

pub fn load_stored_account_shared() -> Result<Option<StoredAccount>, CloudError> {
    type Entry = SharedEntry;
    /// #648: no cached answer is ever older than this. A keychain update whose file write
    /// failed leaves no mark the cache key can see — so the key alone cannot be trusted
    /// forever; within the TTL the read goes through and the keychain answer wins.
    const TTL: std::time::Duration = std::time::Duration::from_secs(1);
    let _account = crate::account_session::lock();
    let path = account_file_path();
    // The revoked mark is outside the sign-in file so a process that still has the sign-in cached
    // cannot miss the mark's arrival: once it exists the shared cache is bypassed entirely.
    if revoked_file_path().exists() {
        return load_stored_account();
    }
    // #648: the cache key is the file's CONTENT, never its metadata. A same-length rewrite
    // inside one mtime tick — or a filesystem that keeps no inode or a weak creation time
    // (FAT, network shares) — is still a change. The file is small, and reading it costs no
    // keychain call, which is what the cache exists to save.
    let key = match std::fs::read(&path) {
        Ok(bytes) => Some(content_cache_key(&bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        // A stat or read ERROR is no cache shape: read through, where the real error is
        // reported — never cached as "no file".
        Err(_) => return load_stored_account(),
    };
    let mut cache = SHARED_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((seen_path, entry)) = cache.as_ref()
        && *seen_path == path
        && entry.key == key
        && entry.at.elapsed() < TTL
    {
        return Ok(entry.cached.clone());
    }
    let fresh = load_stored_account()?;
    *cache = Some((
        path.clone(),
        Entry {
            key,
            at: std::time::Instant::now(),
            cached: fresh.clone(),
        },
    ));
    Ok(fresh)
}

/// Write the desktop account to the keychain and the private file.
/// The file is always written: a keyring build without a real backend can
/// report success and then forget the secret when the process exits.
pub(crate) fn save_stored_account(stored: &StoredAccount) -> Result<(), CloudError> {
    let raw = stored.encode()?;
    // #648: a SAVE fails closed when its lock cannot be taken — a save that lands outside the
    // locked ordering can write a signed-out account back, the exact harm the lock exists to
    // prevent. The exception writers are sign-out and the revoke marks: they fail SAFE (the
    // signed-out side) and proceed without the lock, because a signed-out state that cannot
    // be written is the dangerous one. Platforms without a cross-process lock are the
    // single-process app sandboxes, where the in-process lock is the whole story.
    let _lock = try_lock_account_file()?;
    let _ = keyring_save(&raw);
    let written = write_secret_file(&raw);
    if written.is_ok() {
        clear_revoked_credentials();
    }
    invalidate_shared_cache();
    written
}

/// #648: save only while the sign-in on disk is still this user on this server — a sign-out
/// that already removed it is never overwritten back into existence. The check and the write
/// are one locked section, so a sign-out cannot slip between them either.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn save_stored_account_if(
    user_id: &str,
    server_url: &str,
    stored: &StoredAccount,
) -> Result<bool, CloudError> {
    locked_compare_and_save(|current| {
        let matches = current.is_some_and(|current| {
            current.user_id == user_id
                && current.server_url.trim_end_matches('/') == server_url.trim_end_matches('/')
        });
        matches.then(|| stored.clone())
    })
}

/// The seam probe's save: test-support binaries are separate crates, so they cannot call the
/// crate-private production save directly. The production API stays crate-private.
#[cfg(feature = "test-support")]
pub fn save_stored_account_for_test(stored: &StoredAccount) -> Result<(), CloudError> {
    save_stored_account(stored)
}

/// How long sign-out retries a private-file removal that the OS refuses. Windows may hold a
/// file open briefly in a scanner or indexer; a refusal that disappears inside this bound is
/// not a sign-out failure. Past it the caller is told clearly.
const ACCOUNT_REMOVE_RETRY_BOUND: std::time::Duration = std::time::Duration::from_millis(250);
const ACCOUNT_REMOVE_RETRY_STEP: std::time::Duration = std::time::Duration::from_millis(10);

fn remove_account_file() -> Result<(), CloudError> {
    #[cfg(any(test, feature = "test-support"))]
    if FAIL_ACCOUNT_REMOVE_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(CloudError::Unexpected(
            "the test's injected account removal failure".into(),
        ));
    }
    remove_account_file_with_retries(&account_file_path(), |path| std::fs::remove_file(path))
}

fn remove_account_file_with_retries(
    path: &std::path::Path,
    mut remove: impl FnMut(&std::path::Path) -> std::io::Result<()>,
) -> Result<(), CloudError> {
    let started = std::time::Instant::now();
    loop {
        match remove(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                let elapsed = started.elapsed();
                if elapsed >= ACCOUNT_REMOVE_RETRY_BOUND {
                    return Err(CloudError::Unexpected(format!(
                        "the saved Buwiz sign-in file could not be removed: {error}"
                    )));
                }
                std::thread::sleep(
                    ACCOUNT_REMOVE_RETRY_STEP.min(ACCOUNT_REMOVE_RETRY_BOUND - elapsed),
                );
            }
        }
    }
}

/// Remove the keychain entry and the private file, retrying a briefly held file and reporting
/// a removal that still fails instead of silently leaving the sign-in in place.
pub(crate) fn clear_stored_account() -> Result<(), CloudError> {
    invalidate_shared_cache();
    keyring_delete();
    // N10: the atomic save's own temporary files hold the same refresh token while they
    // lie around — a write cut off mid-save leaves one — so sign-out removes them too.
    sweep_write_temps_scoped(&account_file_path(), true);
    remove_account_file()
}

/// The save's sibling temporary files (`<file>.write-*`), swept at the start of every save
/// (a crashed earlier write leaves one behind) and on sign-out (N10).
fn sweep_write_temps(path: &std::path::Path) {
    sweep_write_temps_scoped(path, false);
}

/// #6: the lock is in-process only, so an unscoped sweep would delete ANOTHER process's
/// in-flight temp (the app's, while the daemon saves) — on Unix the app's rename then gets
/// ENOENT and the save fails with the old token kept; on a desktop without a keyring the
/// rotated refresh token is lost. A save sweeps only this process's own temps, temps whose
/// pid is dead, and temps an hour old; sign-out sweeps all, as nothing of the account may
/// stay.
fn sweep_write_temps_scoped(path: &std::path::Path, all: bool) {
    let Some(folder) = path.parent() else {
        return;
    };
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let prefix = format!("{name}.write-");
    let own = std::process::id().to_string();
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let Some(file) = entry.file_name().to_str().map(|f| f.to_owned()) else {
                continue;
            };
            let Some(pid) = file.strip_prefix(&prefix) else {
                continue;
            };
            // #648: never on pid evidence. A dead pid and a live one across a sandbox boundary
            // read exactly alike (ESRCH on unix, an open refusal on Windows), so the liveness
            // probe cannot tell a dead save from a live one — only this process's own temps and
            // temps an hour old are taken. A crashed writer's temp lingers at most the hour.
            let take = all
                || pid == own
                || entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|at| at.elapsed().ok())
                    .is_some_and(|age| age.as_secs() > 3600);
            if take {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Remove the saved sign-in for a sign-out, and make sure it is gone: read back, removed once more, then
/// overwritten with nothing where it still reads (an empty keychain entry or file is not a sign-in). An error
/// means a sign-in still reads back on this device.
/// The explicit "signed out" record a sign-out writes when the file cannot be removed (the
/// ruling): a definite nobody that decodes as nobody, never as a torn read. Zero bytes is NOT
/// a nobody — the in-place truncate-then-write fallback leaves exactly that mid-write on a
/// torn read, and reading it as signed-out would exit the daemon on a same-owner refresh and
/// sign the app's own user out for nothing (on Windows the fallback is common: a rename onto
/// a file a scanner or the indexer holds open is ACCESS_DENIED).
pub(crate) const SIGNED_OUT_SENTINEL: &str = "{\"signed_out\":true}\n";

#[cfg(any(test, feature = "test-support"))]
pub(crate) static FAIL_ACCOUNT_REMOVE_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "test-support"))]
pub(crate) static FAIL_ACCOUNT_OVERWRITE_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Test-support seam: make the OS file removal step fail while the sign-in's bytes stay on disk.
/// Production never carries the seam unless the feature is explicitly enabled.
#[cfg(feature = "test-support")]
pub fn fail_account_remove_for_test(fail: bool) {
    FAIL_ACCOUNT_REMOVE_FOR_TEST.store(fail, std::sync::atomic::Ordering::SeqCst);
}

/// Test-support seam: make the sign-out sentinel overwrite fail too, so the revoked sign-in
/// really remains readable. Production never carries the seam unless the feature is explicitly enabled.
#[cfg(feature = "test-support")]
pub fn fail_account_overwrite_for_test(fail: bool) {
    FAIL_ACCOUNT_OVERWRITE_FOR_TEST.store(fail, std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn forget_stored_account() -> Result<(), CloudError> {
    // #648: the per-writer lock ruling. Sign-out and revoke FAIL SAFE — a lock that cannot be
    // taken never keeps the account signed in (fail safe is signed OUT), so this path proceeds
    // best-effort. Every other writer — the plain save and the compare-and-save — fails closed:
    // no lock, no write.
    let _lock = lock_account_file();
    #[cfg(any(test, feature = "test-support"))]
    let remove_fails = FAIL_ACCOUNT_REMOVE_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(any(test, feature = "test-support")))]
    let remove_fails = false;
    let _ = remove_fails;
    let first_clear = clear_stored_account();
    if !sign_in_reads_back() {
        return Ok(());
    }
    let second_clear = clear_stored_account();
    if !sign_in_reads_back() {
        return Ok(());
    }
    let clear_error = first_clear.err().or(second_clear.err());
    if keyring_load().is_some() {
        let _ = keyring_save(SIGNED_OUT_SENTINEL);
    }
    #[cfg(any(test, feature = "test-support"))]
    let overwrite_fails = FAIL_ACCOUNT_OVERWRITE_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(any(test, feature = "test-support")))]
    let overwrite_fails = false;
    if (remove_fails || account_file_path().exists()) && !overwrite_fails {
        let _ = write_secret_file(SIGNED_OUT_SENTINEL);
    }
    if sign_in_reads_back() {
        let detail = clear_error
            .map(|error| format!(": {error}"))
            .unwrap_or_default();
        return Err(CloudError::Unexpected(format!(
            "the saved Buwiz sign-in could not be removed{detail}"
        )));
    }
    clear_revoked_credentials();
    Ok(())
}

fn sign_in_reads_back() -> bool {
    matches!(load_stored_account_raw(), Ok(Some(_)))
}

/// The saved sign-in's file: in the device folder (`platform::device_dir`), whichever room is open.
pub(crate) fn account_file_path() -> PathBuf {
    if let Some(path) = crate::test_env::var_os(ENV_ACCOUNT_FILE) {
        return PathBuf::from(path);
    }
    crate::platform::device_dir().join(ACCOUNT_FILE_NAME)
}

#[cfg(test)]
static FAIL_ATOMIC_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// #648: the cross-process lock ordering every write and removal of the sign-in file, so a
/// save and a sign-out in two processes never interleave. The lock is a sibling file —
/// `account.json.lock` — never the sign-in file itself, which is atomically replaced and can
/// be absent. In-process callers already serialize on the account-session lock, so the flock
/// is never taken twice by one process. Best effort: a filesystem that cannot lock answers
/// None and the write proceeds as before, never a new failure mode for a save.
fn account_lock_path() -> PathBuf {
    let mut path = account_file_path().into_os_string();
    path.push(".lock");
    PathBuf::from(path)
}

#[cfg(unix)]
fn try_lock_account_file() -> Result<Option<std::fs::File>, CloudError> {
    use std::os::unix::io::AsRawFd;
    let path = account_lock_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| {
            CloudError::Unexpected(format!("the account lock file does not open: {error}"))
        })?;
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0;
    if !locked {
        return Err(CloudError::Unexpected(
            "the account lock file does not lock".to_owned(),
        ));
    }
    Ok(Some(file))
}

#[cfg(windows)]
fn try_lock_account_file() -> Result<Option<std::fs::File>, CloudError> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LockFileEx};
    let path = account_lock_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| {
            CloudError::Unexpected(format!("the account lock file does not open: {error}"))
        })?;
    let mut overlapped = unsafe { std::mem::zeroed() };
    let locked = unsafe {
        LockFileEx(
            file.as_raw_handle() as _,
            LOCKFILE_EXCLUSIVE_LOCK,
            0,
            1,
            0,
            &mut overlapped,
        )
    } != 0;
    if !locked {
        return Err(CloudError::Unexpected(
            "the account lock file does not lock".to_owned(),
        ));
    }
    Ok(Some(file))
}

/// The platforms without a cross-process lock are the single-process app sandboxes, where
/// the in-process account-session lock is the whole story: Ok(None) is "unsupported", never
/// a failure — unlike a lock that exists but cannot be taken, which is the error above.
#[cfg(not(any(unix, windows)))]
fn try_lock_account_file() -> Result<Option<std::fs::File>, CloudError> {
    Ok(None)
}

/// Best-effort lock for the unconditional writers (save, sign-out): a filesystem that cannot
/// lock answers None and the write proceeds as before, never a new failure mode for a save.
fn lock_account_file() -> Option<std::fs::File> {
    try_lock_account_file().ok().flatten()
}

/// #648: the compare-and-save the rotation and profile merges route through. The decision
/// closure reads the CURRENT on-disk sign-in inside the locked section and answers what to
/// write, if anything — a sign-out in another process can neither slip between the check and
/// the write nor be overwritten back into existence by one. Unlike the unconditional writers,
/// a compare-and-save whose lock cannot be taken FAILS (nothing is written): a check outside
/// the lock is exactly the race this section exists to close.
/// #648 test hook: park inside the compare-and-save after the check and before the write,
/// so the sign-out-in-the-gap race is not a matter of luck. Keyed by the account path: the
/// test binary runs every test in parallel threads of one process, so a process-wide pause
/// would park any unrelated compare-and-save and deadlock the binary — the hook fires only
/// for the file the arming test owns.
#[cfg(test)]
pub(crate) static CHECK_SAVE_PAUSE_FOR_TEST: std::sync::Mutex<
    Option<(
        std::path::PathBuf,
        std::sync::Arc<std::sync::Barrier>,
        std::sync::Arc<std::sync::Barrier>,
    )>,
> = std::sync::Mutex::new(None);

pub(crate) fn locked_compare_and_save(
    decide: impl FnOnce(Option<&StoredAccount>) -> Option<StoredAccount>,
) -> Result<bool, CloudError> {
    let _lock = try_lock_account_file()?;
    let current = load_stored_account()?;
    let Some(next) = decide(current.as_ref()) else {
        return Ok(false);
    };
    #[cfg(test)]
    {
        let pause = CHECK_SAVE_PAUSE_FOR_TEST
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some((path, parked, release)) = pause {
            if path == account_file_path() {
                parked.wait();
                release.wait();
            }
        }
    }
    let raw = next.encode()?;
    let _ = keyring_save(&raw);
    let written = write_secret_file(&raw);
    invalidate_shared_cache();
    written?;
    Ok(true)
}

/// Test hook: park the atomic write just before its rename, so the save/sign-out race is not
/// a matter of luck. The first barrier signals the park, the second releases it. Keyed by the
/// target path: the test binary runs every test in parallel threads of one process, so a
/// process-wide pause would park an unrelated test's write on a barrier nobody releases.
#[cfg(test)]
pub(crate) static RENAME_PAUSE_FOR_TEST: std::sync::Mutex<
    Option<(
        std::path::PathBuf,
        std::sync::Arc<std::sync::Barrier>,
        std::sync::Arc<std::sync::Barrier>,
    )>,
> = std::sync::Mutex::new(None);

/// #648 box 5: the pause hook is process-wide; every test that arms it disarms it at the end,
/// even when the test fails — a parked hook left armed would park every later save of the
/// process on a barrier nobody releases, hanging the rest of the suite.
#[cfg(test)]
pub(crate) struct RenamePauseReset;
#[cfg(test)]
impl Drop for RenamePauseReset {
    fn drop(&mut self) {
        *RENAME_PAUSE_FOR_TEST
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

fn write_secret_file(raw: &str) -> Result<(), CloudError> {
    let path = account_file_path();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            CloudError::Unexpected(format!("could not store the Buwiz account ({error})"))
        })?;
    }
    // Atomic (#4): the content lands in a sibling temporary file first and one rename puts it
    // over the live one — a reader (the headless daemon's per-batch check) sees the old sign-in
    // whole or the new one whole, never the empty or torn window of a truncate-then-write.
    sweep_write_temps(&path);
    let mut temp_name = path.as_os_str().to_os_string();
    temp_name.push(format!(".write-{}", std::process::id()));
    let temp = std::path::PathBuf::from(temp_name);
    let mut permission_denied = false;
    let written = (|| -> Result<(), CloudError> {
        let mut deny = |error: &std::io::Error| {
            if error.kind() == std::io::ErrorKind::PermissionDenied {
                permission_denied = true;
            }
        };
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temp)
            .map_err(|error| {
                deny(&error);
                CloudError::Unexpected(format!("could not store the Buwiz account ({error})"))
            })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(raw.as_bytes()).map_err(|error| {
            CloudError::Unexpected(format!("could not store the Buwiz account ({error})"))
        })?;
        let _ = file.sync_all();
        drop(file);
        // std::fs::rename replaces an existing target on Windows too (MoveFileExW with
        // REPLACE_EXISTING in std since 1.55): no remove-then-rename, so no window where the
        // file is simply gone (N4 — a daemon reading in that window saw nobody signed in and
        // exited on a same-owner refresh).
        #[cfg(test)]
        if let Some((pause_path, parked, release)) = RENAME_PAUSE_FOR_TEST
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
        {
            if pause_path == path {
                parked.wait();
                release.wait();
            }
        }
        #[cfg(test)]
        if FAIL_ATOMIC_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = std::fs::remove_file(&temp);
            // a full disk: neither a permission refusal nor a read-only folder
            return Err(CloudError::Unexpected(
                "could not store the Buwiz account (No space left on device (os error 28))".into(),
            ));
        }
        std::fs::rename(&temp, &path).map_err(|error| {
            deny(&error);
            CloudError::Unexpected(format!("could not store the Buwiz account ({error})"))
        })?;
        #[cfg(unix)]
        if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && let Ok(folder) = std::fs::File::open(folder)
        {
            let _ = folder.sync_all();
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    if let Err(atomic_error) = written {
        // N5: the in-place fallback is for the cases that mean "the folder, not the disk":
        // the sign-out's own overwrite — the sentinel today, an empty write of before — (it
        // must land even in a read-only folder, and it destroys nothing a truncation could
        // lose: S1 — without the sentinel here, a remove that failed AND an atomic write
        // failing for another reason, a full disk or a sharing violation, would leave the
        // OLD ACCOUNT FILE in place and the user signed in after signing out) and a
        // permission refusal (a read-only folder: the temp or the rename is refused though
        // the file itself is writable). ANY other error — a full disk above all — leaves
        // the live file UNTOUCHED: truncating it first and then failing would destroy the
        // sign-in the atomic write exists to protect.
        if raw.is_empty() || raw.trim() == SIGNED_OUT_SENTINEL.trim() || permission_denied {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .map_err(|error| {
                    CloudError::Unexpected(format!(
                        "could not store the Buwiz account ({atomic_error}; {error})"
                    ))
                })?;
            file.write_all(raw.as_bytes()).map_err(|error| {
                CloudError::Unexpected(format!("could not store the Buwiz account ({error})"))
            })?;
            let _ = file.sync_all();
        } else {
            return Err(atomic_error);
        }
    }
    bir_submit::ios_storage::protect_file(&path);
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_entry() -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
}

// `BUWIZ_NO_KEYCHAIN=1`: no call below reaches the OS keychain. A read finds
// nothing (the private file, if any, still answers), a write reports failure
// (the private file is still written), a delete has nothing to delete.

// #648 test seam: an in-memory keychain, so tests can exercise the keychain-wins paths
// without ever touching the OS keychain. `None` is disarmed (the real backend answers);
// `Some(content)` is armed with the entry's content (`None` inside: no entry). The seam is
// thread-local: tests run in parallel threads of one process, so one test's armed keychain
// must never answer another test's read.
#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
thread_local! {
    static MEMORY_KEYRING: std::cell::RefCell<Option<Option<String>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
fn memory_keyring() -> Option<Option<String>> {
    MEMORY_KEYRING.with(|slot| slot.borrow().clone())
}

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
fn memory_keyring_write(content: Option<String>) -> bool {
    MEMORY_KEYRING.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_some() {
            *slot = Some(content);
            true
        } else {
            false
        }
    })
}

// Test seam for the bounded OS read: when armed, this function answers instead of the real
// keychain, so a test can prove a read that never answers is cut off inside the bound without
// ever touching the OS store. Thread-local, because the tests run in parallel threads of one
// process: one test's armed read never answers another test's call. `None` is disarmed.
#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
type TestKeyringRead = fn() -> Option<String>;

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
thread_local! {
    static TEST_KEYRING_READ: std::cell::Cell<Option<TestKeyringRead>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
fn test_keyring_read() -> Option<fn() -> Option<String>> {
    TEST_KEYRING_READ.with(|read| read.get())
}

/// Arm the substitute OS keychain read for this thread's test;
/// [`disarm_test_keyring_read`] restores the real one.
#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
pub fn arm_test_keyring_read(read: fn() -> Option<String>) {
    TEST_KEYRING_READ.with(|slot| slot.set(Some(read)));
}

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
pub fn disarm_test_keyring_read() {
    TEST_KEYRING_READ.with(|slot| slot.set(None));
}

/// Arm this thread's in-memory keychain (empty) for a test. The test disarms it with
/// [`disarm_memory_keyring`], or the next arm starts empty again.
#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
pub fn arm_memory_keyring() {
    MEMORY_KEYRING.with(|slot| *slot.borrow_mut() = Some(None));
}

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
pub fn disarm_memory_keyring() {
    MEMORY_KEYRING.with(|slot| *slot.borrow_mut() = None);
}

/// How long one OS keychain read may take to answer. A healthy store answers in milliseconds;
/// this bound only cuts off one that prompts or hangs (a locked login keychain, a Linux Secret
/// Service prompt), so the account open is never held up for it: each read waits at most 5
/// seconds, the read is treated as unreadable and the private file answers instead. The helper
/// thread is detached; a store that never answers leaves it parked inside the OS call. One read
/// is shared process-wide while it is in flight: startup asks for the sign-in more than once (the
/// presence check, then the load), and callers reuse the in-flight read within the same budget
/// instead of stacking another 5-second wait — and another parked thread, and maybe another
/// prompt — on the first. A read that answered in time is never cached: the next call reads the
/// store afresh with its own at-most-5-second budget, because sign-in and sign-out change it.
/// Once a read has timed out, no later read waits: the timed-out read stays the only read for
/// that keychain generation, and callers answer from the file without waiting again. If it
/// answers late in the same generation its value is used; if a save or delete has advanced the
/// generation, the late answer is dropped and the slot cleared, so a later call may read the
/// changed store again.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const KEYRING_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The shared read's outcome: still running, answered, or the helper's read panicked.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
enum KeyringReadState {
    Running,
    Done(Option<String>),
    Failed,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct KeyringReadShared {
    state: std::sync::Mutex<KeyringReadState>,
    answered: std::sync::Condvar,
    timeout_logged: std::sync::atomic::AtomicBool,
    generation: u64,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct KeyringReadSlot {
    shared: std::sync::Arc<KeyringReadShared>,
    deadline: std::time::Instant,
}

/// Writes move this generation forward. A keychain read captures it when the helper starts; an
/// answer that arrives after a save or delete belongs to the old store and is never used.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static KEYRING_WRITE_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
thread_local! {
    static TEST_KEYRING_WRITE_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_write_generation() -> u64 {
    #[cfg(any(test, feature = "test-support"))]
    if test_keyring_read().is_some() {
        return TEST_KEYRING_WRITE_GENERATION.with(|generation| generation.get());
    }
    KEYRING_WRITE_GENERATION.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn bump_keyring_write_generation() {
    #[cfg(any(test, feature = "test-support"))]
    if test_keyring_read().is_some() {
        TEST_KEYRING_WRITE_GENERATION.with(|generation| generation.set(generation.get() + 1));
        return;
    }
    KEYRING_WRITE_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// The process-wide in-flight read. It stays after a timeout — never a second OS read for the
/// same generation — so a late answer can still be judged; it is cleared the moment an answer
/// (or a failure) is consumed, because the store may have changed by the next call.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static KEYRING_READ_SLOT: std::sync::Mutex<Option<KeyringReadSlot>> = std::sync::Mutex::new(None);

// Test builds keep the slot per thread when the seam is armed: the tests run in parallel threads
// of one process, and one test's hanging read must never be another test's in-flight read. The
// mechanism is the same code; only where the slot lives differs, and production has no seam.
#[cfg(all(
    not(any(target_os = "android", target_os = "ios")),
    any(test, feature = "test-support")
))]
thread_local! {
    static TEST_KEYRING_READ_SLOT: std::cell::RefCell<Option<KeyringReadSlot>> =
        const { std::cell::RefCell::new(None) };
    /// Helper threads this thread's calls started: the spawn happens on the caller's thread, so a
    /// parallel test's reads never count toward this one's — the proof that two calls start one.
    static TEST_KEYRING_READ_SPAWNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Start the read on its helper thread — or reuse the one already in flight — and answer what it
/// says within the budget that is left of it. The slot handling is inside here; the waiting never
/// holds a lock.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn bounded_keyring_read(read: impl FnOnce() -> Option<String> + Send + 'static) -> Option<String> {
    fn start(
        slot: &mut Option<KeyringReadSlot>,
        read: impl FnOnce() -> Option<String> + Send + 'static,
    ) -> KeyringReadSlot {
        let shared = std::sync::Arc::new(KeyringReadShared {
            state: std::sync::Mutex::new(KeyringReadState::Running),
            answered: std::sync::Condvar::new(),
            timeout_logged: std::sync::atomic::AtomicBool::new(false),
            generation: keyring_write_generation(),
        });
        let helper = shared.clone();
        #[cfg(any(test, feature = "test-support"))]
        if test_keyring_read().is_some() {
            TEST_KEYRING_READ_SPAWNS.with(|count| count.set(count.get() + 1));
        }
        std::thread::spawn(move || {
            // The read is the OS's blocking call; a panic in it is a failed read of its
            // own kind, never a timeout, and it must not poison the shared state.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
            {
                let mut state = helper
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *state = match outcome {
                    Ok(value) => KeyringReadState::Done(value),
                    Err(_) => KeyringReadState::Failed,
                };
            }
            helper.answered.notify_all();
        });
        let created = KeyringReadSlot {
            shared,
            deadline: std::time::Instant::now() + KEYRING_READ_TIMEOUT,
        };
        *slot = Some(KeyringReadSlot {
            shared: created.shared.clone(),
            deadline: created.deadline,
        });
        created
    }

    fn take_in_flight(
        slot: &mut Option<KeyringReadSlot>,
        read: impl FnOnce() -> Option<String> + Send + 'static,
    ) -> KeyringReadSlot {
        // Any read already started is the one read: a caller reuses it with what is left of its
        // budget. A finished read cannot linger here — its first caller forgets it when it
        // consumes the outcome — so the only reusable reads are in-flight or timed-out ones.
        if let Some(existing) = slot {
            return KeyringReadSlot {
                shared: existing.shared.clone(),
                deadline: existing.deadline,
            };
        }
        start(slot, read)
    }

    #[cfg(any(test, feature = "test-support"))]
    let in_flight = if test_keyring_read().is_some() {
        TEST_KEYRING_READ_SLOT.with(|slot| {
            let mut borrowed = slot.borrow_mut();
            take_in_flight(&mut borrowed, read)
        })
    } else {
        let mut slot = KEYRING_READ_SLOT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        take_in_flight(&mut slot, read)
    };
    #[cfg(not(any(test, feature = "test-support")))]
    let in_flight = {
        let mut slot = KEYRING_READ_SLOT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        take_in_flight(&mut slot, read)
    };

    let mut state = in_flight
        .shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        let finished = match &*state {
            KeyringReadState::Done(value) => Some(Ok(value.clone())),
            KeyringReadState::Failed => Some(Err(())),
            KeyringReadState::Running => None,
        };
        if let Some(finished) = finished {
            drop(state);
            // The read is over: forget it, so the next call reads the store as it is then. An
            // answer from before a save or delete is not that store: drop it, never use it.
            let stale = in_flight.shared.generation != keyring_write_generation();
            forget_keyring_read_slot(&in_flight);
            if stale {
                tracing::debug!(
                    "the OS keychain sign-in read answered after the keychain changed; the stale answer was dropped"
                );
                return None;
            }
            return match finished {
                Ok(value) => value,
                Err(()) => {
                    tracing::warn!(
                        "the OS keychain sign-in read failed; the saved-account file answers instead"
                    );
                    None
                }
            };
        }
        let remaining = in_flight
            .deadline
            .saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            drop(state);
            // The slot stays — no second read starts for this generation — and a late answer
            // is used only if the keychain was not written in between. Every caller past the
            // budget takes this branch; the log line is the read's, once.
            if !in_flight
                .shared
                .timeout_logged
                .swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                tracing::warn!(
                    "the OS keychain did not answer the sign-in read within {} seconds; the saved-account file answers instead",
                    KEYRING_READ_TIMEOUT.as_secs()
                );
            }
            return None;
        }
        let (guard, _) = in_flight
            .shared
            .answered
            .wait_timeout(state, remaining)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state = guard;
    }
}

/// Forget a finished read, in whichever slot holds it. A timed-out read is never finished (its
/// helper is still inside the OS), so the one-read-per-process rule survives this untouched.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn forget_keyring_read_slot(finished: &KeyringReadSlot) {
    let same = |slot: &Option<KeyringReadSlot>| {
        slot.as_ref()
            .is_some_and(|held| std::sync::Arc::ptr_eq(&held.shared, &finished.shared))
    };
    #[cfg(any(test, feature = "test-support"))]
    if test_keyring_read().is_some() {
        TEST_KEYRING_READ_SLOT.with(|slot| {
            let mut borrowed = slot.borrow_mut();
            if same(&borrowed) {
                *borrowed = None;
            }
        });
        return;
    }
    let mut slot = KEYRING_READ_SLOT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if same(&slot) {
        *slot = None;
    }
}

/// Drop an already answered read from before a write before the next load chooses its read. The
/// helper has finished by then, so the fresh read cannot stack a second OS call on it. A stale
/// read that is still running stays the only read until it answers.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn clear_stale_finished_keyring_read() {
    let clear = |slot: &mut Option<KeyringReadSlot>| {
        let stale_finished = slot.as_ref().is_some_and(|held| {
            held.shared.generation != keyring_write_generation()
                && matches!(
                    &*held
                        .shared
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    KeyringReadState::Done(_) | KeyringReadState::Failed
                )
        });
        if stale_finished {
            *slot = None;
        }
    };
    #[cfg(any(test, feature = "test-support"))]
    if test_keyring_read().is_some() {
        TEST_KEYRING_READ_SLOT.with(|slot| clear(&mut slot.borrow_mut()));
        return;
    }
    let mut slot = KEYRING_READ_SLOT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    clear(&mut slot);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_load() -> Option<String> {
    clear_stale_finished_keyring_read();
    // A test-armed OS-read probe answers before the in-memory keychain, so the probe always
    // exercises the bounded read path it installed.
    #[cfg(any(test, feature = "test-support"))]
    if let Some(read) = test_keyring_read() {
        return bounded_keyring_read(read);
    }
    #[cfg(any(test, feature = "test-support"))]
    if let Some(content) = memory_keyring() {
        return content.filter(|raw| !raw.trim().is_empty());
    }
    if crate::platform::keychain_disabled() {
        return None;
    }
    // The entry carries no thread-local state of its own — it is the service and account names —
    // but resolving it here keeps even that construction on the caller's thread; only the
    // blocking Security-framework read runs on the helper.
    let entry = keyring_entry().ok();
    bounded_keyring_read(move || {
        entry
            .and_then(|entry| entry.get_password().ok())
            .filter(|value| !value.trim().is_empty())
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_save(raw: &str) -> bool {
    bump_keyring_write_generation();
    #[cfg(any(test, feature = "test-support"))]
    if memory_keyring_write(Some(raw.to_owned())) {
        return true;
    }
    if crate::platform::keychain_disabled() {
        return false;
    }
    keyring_entry()
        .and_then(|entry| entry.set_password(raw))
        .is_ok()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn keyring_delete() {
    bump_keyring_write_generation();
    #[cfg(any(test, feature = "test-support"))]
    if memory_keyring_write(None) {
        return;
    }
    if crate::platform::keychain_disabled() {
        return;
    }
    if let Ok(entry) = keyring_entry() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(error) => tracing::debug!("Buwiz keychain entry not deleted: {error}"),
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn keyring_load() -> Option<String> {
    None
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn keyring_save(_raw: &str) -> bool {
    false
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn keyring_delete() {}

pub struct BlockingHttp {
    client: reqwest::blocking::Client,
}

impl BlockingHttp {
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self { client }
    }
}

impl Default for BlockingHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for BlockingHttp {
    fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
        let method = reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|_| CloudError::Unexpected("unsupported HTTP method".into()))?;
        let mut builder = self
            .client
            .request(method, &request.url)
            .header("accept", "application/json");
        if !request.body.is_empty() || request.method != "GET" {
            builder = builder.header("content-type", request.content_type);
        }
        if let Some(token) = &request.bearer {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if !request.body.is_empty() {
            // Spin's current WASI HTTP host can trap while reading a streamed
            // request body. buwiz-server already accepts the same payload in
            // `x-buwiz-request-body` and then discards the stream. Send both.
            builder = builder
                .header(
                    "x-buwiz-request-body",
                    standard_b64(request.body.as_bytes()),
                )
                .header("x-buwiz-request-body-enc", "b64")
                .body(request.body.clone());
        }
        let response = builder
            .send()
            .map_err(|error| CloudError::Network(error.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .map_err(|error| CloudError::Network(error.to_string()))?;
        Ok(HttpResponse { status, body })
    }
}

fn interpret_token_response(
    status: u16,
    body: &str,
    allow_pending: bool,
) -> Result<Poll, CloudError> {
    let value = match serde_json::from_str::<Value>(body) {
        Ok(value) => value,
        Err(_) if !(200..300).contains(&status) => {
            return Err(CloudError::Server {
                description: format!("the Buwiz server returned HTTP {status}"),
            });
        }
        Err(_) => {
            return Err(CloudError::Unexpected(
                "the server returned an unexpected sign-in response".into(),
            ));
        }
    };
    let error = value.get("error").and_then(Value::as_str).unwrap_or("");
    if allow_pending && error == "authorization_pending" {
        return Ok(Poll::Pending);
    }
    if allow_pending && error == "slow_down" {
        return Ok(Poll::SlowDown);
    }
    if error == "invalid_grant" || error == "invalid_token" || status == 401 {
        return Err(CloudError::InvalidGrant);
    }
    if allow_pending && error == "expired_token" {
        // The device code ran out on the server's own clock.
        return Err(CloudError::TimedOut);
    }
    if error == "expired_token" || error == "access_denied" {
        let description = value
            .get("error_description")
            .and_then(Value::as_str)
            .unwrap_or(error);
        return Err(CloudError::Server {
            description: description.to_owned(),
        });
    }
    if !error.is_empty() || !(200..300).contains(&status) {
        return Err(error_from_json(status, &value));
    }
    let access_token = required_str(&value, "access_token")?;
    let refresh_token = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let expires_in = json_i64(&value, "expires_in")
        .or_else(|| json_i64(&value, "expires_in_seconds"))
        .unwrap_or(900)
        .max(1);
    Ok(Poll::Ready(TokenSet {
        access_token,
        refresh_token,
        expires_in,
    }))
}

fn expect_json(status: u16, body: &str) -> Result<Value, CloudError> {
    serde_json::from_str(body).map_err(|_| {
        if (200..300).contains(&status) {
            CloudError::Unexpected("the server returned an unexpected sign-in response".into())
        } else {
            CloudError::Server {
                description: format!("the Buwiz server returned HTTP {status}"),
            }
        }
    })
}

fn error_from_json(status: u16, value: &Value) -> CloudError {
    let description = value
        .get("error_description")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            value
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("the Buwiz server returned HTTP {status}"));
    CloudError::Server { description }
}

fn required_str(value: &Value, key: &str) -> Result<String, CloudError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            CloudError::Unexpected(format!("the server left {key} out of the sign-in response"))
        })
}

fn json_i64(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|item| {
        item.as_i64()
            .or_else(|| item.as_u64().map(|number| number as i64))
            .or_else(|| item.as_str().and_then(|text| text.parse().ok()))
    })
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// Standard base64, no newlines. Matches buwiz-server's `b64` body header.
fn standard_b64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let (chunks, rest) = bytes.as_chunks::<3>();
    for chunk in chunks {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    if rest.len() == 1 {
        let n = u32::from(rest[0]) << 16;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest.len() == 2 {
        let n = (u32::from(rest[0]) << 16) | (u32::from(rest[1]) << 8);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_request_never_debug_prints_its_bearer_or_body() {
        let request = HttpRequest {
            method: "POST",
            url: "https://example.com/token".into(),
            content_type: "application/x-www-form-urlencoded",
            bearer: Some("access-secret-fixture".into()),
            body: "refresh_token=refresh-secret-fixture".into(),
        };
        let printed = format!("{request:?}");
        assert!(!printed.contains("access-secret-fixture"), "{printed}");
        assert!(!printed.contains("refresh-secret-fixture"), "{printed}");
        assert!(printed.contains("https://example.com/token"), "{printed}");
        assert!(printed.contains("<redacted>"), "{printed}");
    }

    use super::*;
    use std::cell::Cell;

    struct Scripted {
        steps: Vec<Result<HttpResponse, CloudError>>,
        seen: Vec<String>,
    }

    impl Http for Scripted {
        fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
            self.seen
                .push(format!("{} {}", request.method, request.url));
            if request
                .bearer
                .as_deref()
                .is_some_and(|token| token.contains("access-secret"))
            {
                assert!(
                    !request.url.contains("access-secret"),
                    "access tokens stay in the Authorization header"
                );
            }
            assert!(
                !self.seen.last().unwrap().contains("refresh-secret"),
                "refresh tokens are not written into the URL"
            );
            self.steps
                .pop()
                .unwrap_or_else(|| Err(CloudError::Unexpected("no scripted response left".into())))
        }
    }

    fn challenge() -> DeviceChallenge {
        DeviceChallenge {
            server_url: "http://localhost:3008".into(),
            device_code: "device-1".into(),
            user_code: "ABCD-EFGH".into(),
            verification_uri: "http://localhost:3008/login/device".into(),
            verification_uri_complete: "http://localhost:3008/login/device?user_code=ABCD-EFGH"
                .into(),
            interval: Duration::from_secs(5),
            expires_at_unix: 10_000,
        }
    }

    fn secrets() -> AccountSecrets {
        AccountSecrets {
            server_url: "http://localhost:3008".into(),
            access_token: "access-secret".into(),
            refresh_token: "refresh-secret".into(),
            access_expires_at_unix: 500,
            user_id: "user-1".into(),
            email: Some("filer@example.test".into()),
            offline: false,
            practice: false,
        }
    }

    #[test]
    fn server_url_precedence_and_rejection() {
        let release = resolve_server_url(None, None, BuildProfile::Release).unwrap();
        assert_eq!(release.url, PRODUCTION_SERVER_URL);
        assert_eq!(release.source, UrlSource::Default);

        let debug = resolve_server_url(None, None, BuildProfile::Debug).unwrap();
        assert_eq!(debug.url, DEV_SERVER_URL);
        assert_eq!(debug.source, UrlSource::Default);

        let blanks = resolve_server_url(Some("  "), Some(""), BuildProfile::Release).unwrap();
        assert_eq!(blanks.url, PRODUCTION_SERVER_URL);
        assert_eq!(blanks.source, UrlSource::Default);

        let from_build = resolve_server_url(
            None,
            Some(" https://staging.example.test/ "),
            BuildProfile::Release,
        )
        .unwrap();
        assert_eq!(from_build.url, "https://staging.example.test");
        assert_eq!(from_build.source, UrlSource::Build);

        let from_env = resolve_server_url(
            Some(" http://localhost:3008/ "),
            Some("https://staging.example.test"),
            BuildProfile::Release,
        )
        .unwrap();
        assert_eq!(from_env.url, "http://localhost:3008");
        assert_eq!(from_env.source, UrlSource::Environment);

        assert_eq!(
            profile_server_url(BuildProfile::Release),
            PRODUCTION_SERVER_URL
        );
        assert_eq!(profile_server_url(BuildProfile::Debug), DEV_SERVER_URL);
        assert_eq!(
            normalize_server_url("http://[::1]:3008").unwrap(),
            "http://[::1]:3008"
        );
        // Plain http is for this computer only: the sign-in code and the tokens go to this address.
        for local in [
            "http://localhost:3008",
            "http://127.0.0.1:3008",
            "http://LOCALHOST",
        ] {
            assert!(normalize_server_url(local).is_ok(), "{local}");
        }
        for elsewhere in [
            "http://api.buwiz.com",
            "http://192.0.2.1:3008",
            "http://10.0.2.2:3008",
            "http://localhost.example",
            "http://[2001:db8::1]:3008",
        ] {
            assert_eq!(
                normalize_server_url(elsewhere),
                Err(ServerUrlError::PlainHttp),
                "{elsewhere}"
            );
        }
        assert_eq!(
            normalize_server_url("https://192.0.2.1:3008").unwrap(),
            "https://192.0.2.1:3008"
        );
        assert!(matches!(
            normalize_server_url(""),
            Err(ServerUrlError::Empty)
        ));
        assert!(matches!(
            normalize_server_url("javascript:alert(1)"),
            Err(ServerUrlError::UnsupportedScheme)
        ));
        assert!(matches!(
            normalize_server_url("https://user:pass@api.buwiz.com"),
            Err(ServerUrlError::HasCredentials)
        ));
        assert!(matches!(
            normalize_server_url("https://api.buwiz.com/tax-profiles"),
            Err(ServerUrlError::HasPath)
        ));
        assert!(matches!(
            normalize_server_url("https://api.buwiz.com/?q=1"),
            Err(ServerUrlError::HasQuery)
        ));
        assert!(matches!(
            resolve_server_url(None, Some("javascript:alert(1)"), BuildProfile::Release),
            Err(ServerUrlError::UnsupportedScheme)
        ));
        assert!(matches!(
            resolve_server_url(
                Some("https://api.buwiz.com/tax-profiles"),
                Some("https://staging.example.test"),
                BuildProfile::Debug,
            ),
            Err(ServerUrlError::HasPath)
        ));
    }

    #[test]
    fn account_origin_is_separate_from_the_api_and_follows_the_same_precedence() {
        let release = resolve_account_url(None, None, BuildProfile::Release).unwrap();
        assert_eq!(release.url, PRODUCTION_ACCOUNT_URL);
        assert_eq!(release.source, UrlSource::Default);
        assert_ne!(release.url, PRODUCTION_SERVER_URL);

        let debug = resolve_account_url(None, None, BuildProfile::Debug).unwrap();
        assert_eq!(debug.url, DEV_SERVER_URL);
        assert_eq!(debug.source, UrlSource::Default);

        let from_build = resolve_account_url(
            None,
            Some("https://accounts.example.test"),
            BuildProfile::Release,
        )
        .unwrap();
        assert_eq!(from_build.url, "https://accounts.example.test");
        assert_eq!(from_build.source, UrlSource::Build);

        let from_env = resolve_account_url(
            Some(" http://127.0.0.1:3008/ "),
            Some("https://accounts.example.test"),
            BuildProfile::Release,
        )
        .unwrap();
        assert_eq!(from_env.url, "http://127.0.0.1:3008");
        assert_eq!(from_env.source, UrlSource::Environment);

        let sign_in = account_browser_url(&release.url, AccountBrowser::SignIn, "ABCD-EFGH");
        assert_eq!(
            sign_in,
            "https://account.buwiz.com/login?next=%2Fdevice%3Fuser_code%3DABCD-EFGH"
        );
        assert!(!sign_in.contains("api.buwiz.com"));
        assert!(matches!(
            resolve_account_url(Some("javascript:alert(1)"), None, BuildProfile::Release),
            Err(ServerUrlError::UnsupportedScheme)
        ));
    }

    #[test]
    fn configured_origins_follow_runtime_then_compile_time_then_profile() {
        let profile = active_build_profile();
        let server_runtime = crate::config::var(ENV_SERVER_URL).ok();
        let server = configured_server().unwrap();
        assert_eq!(
            server,
            resolve_server_url(
                server_runtime.as_deref(),
                option_env!("BUWIZ_SERVER_URL"),
                profile,
            )
            .unwrap()
        );
        let account_runtime = crate::config::var(ENV_ACCOUNT_URL).ok();
        let account = configured_account().unwrap();
        assert_eq!(
            account,
            resolve_account_url(
                account_runtime.as_deref(),
                option_env!("BUWIZ_ACCOUNT_URL"),
                profile,
            )
            .unwrap()
        );
        if nonempty(server_runtime.as_deref()).is_none()
            && nonempty(option_env!("BUWIZ_SERVER_URL")).is_none()
        {
            assert_eq!(server.url, profile_server_url(profile));
            assert_eq!(server.source, UrlSource::Default);
        }
        if nonempty(account_runtime.as_deref()).is_none()
            && nonempty(option_env!("BUWIZ_ACCOUNT_URL")).is_none()
        {
            assert_eq!(account.url, profile_account_url(profile));
            assert_eq!(account.source, UrlSource::Default);
        }
    }

    #[test]
    fn device_flow_waits_then_returns_tokens_without_logging_them() {
        let mut http = Scripted {
            steps: vec![
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-secret","refresh_token":"refresh-secret","expires_in":900}"#
                        .into(),
                }),
                Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"slow_down","error_description":"slow down"}"#.into(),
                }),
                Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"authorization_pending"}"#.into(),
                }),
            ],
            seen: Vec::new(),
        };
        let started = start_device(
            &mut Scripted {
                steps: vec![Ok(HttpResponse {
                    status: 200,
                    body: r#"{"device_code":"device-1","user_code":"ABCD-EFGH","verification_uri":"http://localhost:3008/login/device","verification_uri_complete":"http://localhost:3008/login/device?user_code=ABCD-EFGH","expires_in":900,"interval":5}"#.into(),
                })],
                seen: Vec::new(),
            },
            "http://localhost:3008",
            1_000,
            "install-id-of-this-test-0001",
        )
        .unwrap();
        assert_eq!(started.user_code, "ABCD-EFGH");
        assert_eq!(started.interval, Duration::from_secs(5));

        let now = Cell::new(1_000i64);
        let mut slept = Vec::new();
        let tokens = poll_until(&mut http, &started, &mut || now.get(), &mut |delay| {
            slept.push(delay);
            now.set(now.get() + delay.as_secs() as i64);
        })
        .unwrap();
        assert_eq!(tokens.access_token, "access-secret");
        assert_eq!(slept, vec![Duration::from_secs(5), Duration::from_secs(10)]);
        assert!(
            http.seen
                .iter()
                .all(|line| line.ends_with("/auth/device/poll"))
        );
        let secret_debug = format!(
            "{:?}",
            AccountSecrets {
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token,
                ..secrets()
            }
        );
        assert!(!secret_debug.contains("access-secret"));
        assert!(!secret_debug.contains("refresh-secret"));
    }

    #[test]
    fn pending_until_the_deadline_times_out() {
        struct AlwaysPending;
        impl Http for AlwaysPending {
            fn exchange(&mut self, _: &HttpRequest) -> Result<HttpResponse, CloudError> {
                Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"authorization_pending"}"#.into(),
                })
            }
        }
        let now = Cell::new(9_990i64);
        let error = poll_until(
            &mut AlwaysPending,
            &challenge(),
            &mut || now.get(),
            &mut |delay| now.set(now.get() + delay.as_secs() as i64),
        )
        .unwrap_err();
        assert_eq!(error, CloudError::TimedOut);
    }

    /// A phone freezes the app while the person is in the browser: the wall clock jumps, and the first poll after
    /// the app comes back can fail on a dead connection. That poll is tried again, and the sign-in finishes.
    #[test]
    fn a_network_error_after_a_frozen_gap_is_tried_again() {
        let mut http = Scripted {
            // Popped from the end: pending, then a dead connection after the gap, then approved.
            steps: vec![
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-secret","refresh_token":"refresh-secret","expires_in":900}"#
                        .into(),
                }),
                Err(CloudError::Network("connection reset by peer".into())),
                Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"authorization_pending"}"#.into(),
                }),
            ],
            seen: Vec::new(),
        };
        let now = Cell::new(9_000i64);
        let mut sleeps = 0;
        let tokens = poll_until(&mut http, &challenge(), &mut || now.get(), &mut |delay| {
            sleeps += 1;
            // The first wait is the frozen one: four minutes pass on the wall clock.
            let gap = if sleeps == 1 {
                240
            } else {
                delay.as_secs() as i64
            };
            now.set(now.get() + gap);
        })
        .unwrap();
        assert_eq!(tokens.access_token, "access-secret");
        assert_eq!(http.seen.len(), 3);
    }

    /// A gap that outlasts the code's expiry (by the wall clock) ends with the expired message, without another poll.
    #[test]
    fn a_frozen_gap_past_the_codes_expiry_ends_as_expired() {
        let mut http = Scripted {
            steps: vec![Ok(HttpResponse {
                status: 400,
                body: r#"{"error":"authorization_pending"}"#.into(),
            })],
            seen: Vec::new(),
        };
        let now = Cell::new(9_000i64);
        let error = poll_until(&mut http, &challenge(), &mut || now.get(), &mut |_| {
            now.set(now.get() + 2_000)
        })
        .unwrap_err();
        assert_eq!(error, CloudError::TimedOut);
        assert_eq!(http.seen.len(), 1);
        assert!(error.to_string().contains("code expired"));
    }

    /// A clock that never moves and a server that is never reached still end: the wait has a bound of its own.
    #[test]
    fn endless_network_errors_with_a_stuck_clock_still_end() {
        struct Unreachable(usize);
        impl Http for Unreachable {
            fn exchange(&mut self, _: &HttpRequest) -> Result<HttpResponse, CloudError> {
                self.0 += 1;
                Err(CloudError::Network("no route to host".into()))
            }
        }
        let mut http = Unreachable(0);
        let error = poll_until(&mut http, &challenge(), &mut || 1_000, &mut |_| {}).unwrap_err();
        assert_eq!(error, CloudError::TimedOut);
        assert_eq!(http.0, 1000);
    }

    #[test]
    fn a_stopped_wait_ends_as_cancelled_before_the_next_try() {
        struct AlwaysPending(usize);
        impl Http for AlwaysPending {
            fn exchange(&mut self, _: &HttpRequest) -> Result<HttpResponse, CloudError> {
                self.0 += 1;
                Ok(HttpResponse {
                    status: 400,
                    body: r#"{"error":"authorization_pending"}"#.into(),
                })
            }
        }
        let mut http = AlwaysPending(0);
        let mut tries_left = 2;
        let error = poll_until_stopped(
            &mut http,
            &challenge(),
            &mut || 1_000,
            &mut |_| {},
            &mut || {
                if tries_left == 0 {
                    return true;
                }
                tries_left -= 1;
                false
            },
        )
        .unwrap_err();
        assert_eq!(error, CloudError::Cancelled);
        assert_eq!(http.0, 2);
    }

    #[test]
    fn a_sliced_sleep_stops_within_one_slice() {
        let mut slept = Vec::new();
        let mut asked = 0;
        sleep_unless_stopped(
            Duration::from_secs(5),
            Duration::from_millis(200),
            &mut || {
                asked += 1;
                asked > 3
            },
            &mut |piece| slept.push(piece),
        );
        assert_eq!(slept, vec![Duration::from_millis(200); 3]);
        let mut whole = Duration::ZERO;
        sleep_unless_stopped(
            Duration::from_millis(450),
            Duration::from_millis(200),
            &mut || false,
            &mut |piece| whole += piece,
        );
        assert_eq!(whole, Duration::from_millis(450));
    }

    #[test]
    fn the_servers_expired_code_ends_as_expired() {
        let mut http = Scripted {
            steps: vec![Ok(HttpResponse {
                status: 400,
                body: r#"{"error":"expired_token","error_description":"unknown or expired device code"}"#.into(),
            })],
            seen: Vec::new(),
        };
        let error = poll_until(&mut http, &challenge(), &mut || 1_000, &mut |_| {}).unwrap_err();
        assert_eq!(error, CloudError::TimedOut);
    }

    #[test]
    fn the_short_address_drops_the_scheme_and_the_last_slash() {
        assert_eq!(
            short_address("https://account.buwiz.com/device"),
            "account.buwiz.com/device"
        );
        assert_eq!(
            short_address("https://account.buwiz.com/device/"),
            "account.buwiz.com/device"
        );
        assert_eq!(
            short_address("http://localhost:3008/device"),
            "localhost:3008/device"
        );
        assert_eq!(short_address(" http://127.0.0.1:3008/ "), "127.0.0.1:3008");
    }

    #[test]
    fn refresh_replaces_tokens_and_invalid_grant_signs_out() {
        let mut http = Scripted {
            steps: vec![
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"user_id":"user-1","email":"filer@example.test","orgs":[]}"#.into(),
                }),
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"access_token":"access-next","refresh_token":"refresh-next","expires_in":900}"#
                        .into(),
                }),
            ],
            seen: Vec::new(),
        };
        let mut current = secrets();
        current.access_expires_at_unix = 1;
        let SessionUpdate::Online(next) = refresh_session(&mut http, &current, 1_000).unwrap()
        else {
            panic!("expected a fresh session");
        };
        assert_eq!(next.access_token, "access-next");
        assert_eq!(next.refresh_token, "refresh-next");
        assert!(!next.offline);
        assert_eq!(http.seen[0], "POST http://localhost:3008/oauth/token");
        assert_eq!(http.seen[1], "GET http://localhost:3008/me");

        let mut denied = Scripted {
            steps: vec![Ok(HttpResponse {
                status: 400,
                body: r#"{"error":"invalid_grant","error_description":"refresh token revoked"}"#
                    .into(),
            })],
            seen: Vec::new(),
        };
        assert!(matches!(
            refresh_session(&mut denied, &current, 1_000).unwrap(),
            SessionUpdate::SignedOut
        ));
    }

    #[test]
    fn network_failure_keeps_the_session_offline() {
        let mut http = Scripted {
            steps: vec![Err(CloudError::Network("connection refused".into()))],
            seen: Vec::new(),
        };
        let current = secrets();
        let SessionUpdate::Offline(next) = refresh_session(&mut http, &current, 100).unwrap()
        else {
            panic!("expected offline");
        };
        assert!(next.offline);
        assert_eq!(next.refresh_token, current.refresh_token);
        assert_eq!(next.email.as_deref(), Some("filer@example.test"));
    }

    #[test]
    fn status_hides_tokens_and_a_session_for_a_different_server() {
        let resolved =
            resolve_server_url(Some("http://localhost:3008"), None, BuildProfile::Release).unwrap();
        let status = status_from(&resolved, Some(&secrets()));
        let json = serde_json::to_string(&status).unwrap();
        assert!(status.signed_in);
        assert_eq!(status.email.as_deref(), Some("filer@example.test"));
        assert!(!json.contains("access-secret"));
        assert!(!json.contains("refresh-secret"));
        assert!(!json.contains("access_token"));

        let other =
            resolve_server_url(Some("https://api.buwiz.com"), None, BuildProfile::Debug).unwrap();
        let hidden = status_from(&other, Some(&secrets()));
        assert!(!hidden.signed_in);
        assert!(hidden.email.is_none());
    }

    #[test]
    fn request_body_header_uses_standard_base64() {
        assert_eq!(standard_b64(b"hi"), "aGk=");
        assert_eq!(standard_b64(b"{\"a\":1}"), "eyJhIjoxfQ==");
        assert_eq!(standard_b64(b""), "");
    }

    #[test]
    fn stored_account_round_trips_and_rejects_a_partial_record() {
        let stored = StoredAccount::from_secrets(&secrets());
        let encoded = stored.encode().unwrap();
        assert!(!encoded.contains("debug"));
        let decoded = StoredAccount::decode(&encoded).unwrap();
        assert_eq!(decoded.refresh_token, "refresh-secret");
        assert_eq!(decoded.last_refresh_unix, 0);
        assert!(StoredAccount::decode(r#"{"server_url":"http://localhost:3008"}"#).is_err());
        let legacy = StoredAccount::decode(
            r#"{"server_url":"http://localhost:3008","access_token":"a","refresh_token":"r","access_expires_at_unix":1,"user_id":"u","email":null,"offline":false}"#,
        )
        .unwrap();
        assert_eq!(legacy.last_refresh_unix, 0);
        assert!(
            !legacy.practice,
            "a session saved before the field is not practice"
        );
    }

    fn profile_from(body: &str) -> (String, Option<String>, bool) {
        let mut http = Scripted {
            steps: vec![Ok(HttpResponse {
                status: 200,
                body: body.into(),
            })],
            seen: Vec::new(),
        };
        load_profile(&mut http, "http://localhost:3008", "access-secret").unwrap()
    }

    #[test]
    fn the_me_answer_marks_a_practice_account_and_an_older_server_is_not_one() {
        let (_, _, practice) =
            profile_from(r#"{"user_id":"user-1","email":"review@example.test","practice":true}"#);
        assert!(practice);
        let (_, _, practice) = profile_from(r#"{"user_id":"user-1","email":"filer@example.test"}"#);
        assert!(!practice);
        let (_, _, practice) = profile_from(r#"{"user_id":"user-1","practice":"true"}"#);
        assert!(!practice, "only a JSON boolean counts");

        let mut http = Scripted {
            steps: vec![Ok(HttpResponse {
                status: 200,
                body: r#"{"user_id":"user-1","email":"review@example.test","practice":true}"#
                    .into(),
            })],
            seen: Vec::new(),
        };
        let SessionUpdate::Online(next) = refresh_session(&mut http, &secrets(), 100).unwrap()
        else {
            panic!("expected a fresh session");
        };
        assert!(next.practice);
        let stored =
            StoredAccount::decode(&StoredAccount::from_secrets(&next).encode().unwrap()).unwrap();
        assert!(stored.to_secrets().practice);
        let resolved =
            resolve_server_url(Some("http://localhost:3008"), None, BuildProfile::Release).unwrap();
        assert!(status_from(&resolved, Some(&next)).practice);
        assert!(!status_from(&resolved, None).practice);

        let mut offline = Scripted {
            steps: vec![Err(CloudError::Network("connection refused".into()))],
            seen: Vec::new(),
        };
        let SessionUpdate::Offline(kept) = refresh_session(&mut offline, &next, 100).unwrap()
        else {
            panic!("expected offline");
        };
        assert!(kept.practice, "an offline launch stays a practice account");
    }

    #[test]
    fn unreachable_server_stays_unlocked_and_a_revoked_token_closes() {
        assert_eq!(
            gate_after_refresh(RefreshOutcome::Online),
            GateDecision::Open { offline: false }
        );
        assert_eq!(
            gate_after_refresh(RefreshOutcome::Offline),
            GateDecision::Open { offline: true }
        );
        assert_eq!(
            gate_after_refresh(RefreshOutcome::Revoked),
            GateDecision::Closed {
                clear_secrets: true
            }
        );
    }

    #[test]
    fn create_account_opens_signup_with_the_device_page_as_next() {
        let sign_in = account_browser_url(
            "http://localhost:3008/",
            AccountBrowser::SignIn,
            "ABCD-EFGH",
        );
        let create = account_browser_url(
            "http://localhost:3008",
            AccountBrowser::CreateAccount,
            "ABCD-EFGH",
        );
        assert_eq!(
            sign_in,
            "http://localhost:3008/login?next=%2Fdevice%3Fuser_code%3DABCD-EFGH"
        );
        assert_eq!(
            create,
            "http://localhost:3008/signup?next=%2Fdevice%3Fuser_code%3DABCD-EFGH"
        );
    }

    #[test]
    fn the_private_file_round_trips_when_the_keychain_has_no_account() {
        // A test build has the keychain off: it holds no account, and nothing here reaches the real one.
        assert_eq!(keyring_load(), None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ACCOUNT_FILE_NAME);
        crate::test_env::with_var_scoped(ENV_ACCOUNT_FILE, Some(path.to_str().unwrap()), || {
            let stored = StoredAccount::from_secrets(&secrets());
            save_stored_account(&stored).unwrap();
            let loaded = load_stored_account().unwrap().expect("saved account");
            assert_eq!(loaded.refresh_token, "refresh-secret");
            assert_eq!(loaded.email.as_deref(), Some("filer@example.test"));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600);
            }
            clear_stored_account().unwrap();
            assert!(load_stored_account().unwrap().is_none());
            assert!(!path.exists());
        });
    }

    /// The proof machine's locked-keychain hang: the engine thread parked inside
    /// `SecKeychainFindGenericPassword` before the first window existed, and the open never
    /// happened. A read that never answers must be cut off inside the bound, so the open goes on
    /// without it.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn never_answered_keyring_read() -> Option<String> {
        loop {
            std::thread::park();
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    static IN_TIME_THEN_HANG_READ_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn in_time_then_hanging_keyring_read() -> Option<String> {
        if IN_TIME_THEN_HANG_READ_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            std::thread::sleep(KEYRING_READ_TIMEOUT - Duration::from_millis(500));
            return Some("in-time".into());
        }
        never_answered_keyring_read()
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    type KeyringReadGate = (std::sync::Mutex<bool>, std::sync::Condvar);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    static SAVE_READ_GATE: KeyringReadGate =
        (std::sync::Mutex::new(false), std::sync::Condvar::new());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    static DELETE_READ_GATE: KeyringReadGate =
        (std::sync::Mutex::new(false), std::sync::Condvar::new());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    static SAVE_READ_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    static DELETE_READ_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn wait_on_keyring_gate(gate: &'static KeyringReadGate) {
        let mut open = gate
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while !*open {
            open = gate
                .1
                .wait(open)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn open_keyring_gate(gate: &'static KeyringReadGate) {
        *gate
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
        gate.1.notify_all();
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn save_generation_keyring_read() -> Option<String> {
        if SAVE_READ_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            wait_on_keyring_gate(&SAVE_READ_GATE);
            return Some("old-token".into());
        }
        Some("new-token".into())
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn delete_generation_keyring_read() -> Option<String> {
        if DELETE_READ_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            wait_on_keyring_gate(&DELETE_READ_GATE);
            return Some("old-token".into());
        }
        None
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn wait_for_test_keyring_read_answer() {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let finished = TEST_KEYRING_READ_SLOT.with(|slot| {
                slot.borrow().as_ref().is_some_and(|held| {
                    matches!(
                        &*held
                            .shared
                            .state
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                        KeyringReadState::Done(_) | KeyringReadState::Failed
                    )
                })
            });
            if finished {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the released keychain read did not answer"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_keychain_read_that_never_answers_is_cut_off_inside_the_bound() {
        arm_test_keyring_read(never_answered_keyring_read);
        let started = std::time::Instant::now();
        let answer = keyring_load();
        let elapsed = started.elapsed();
        disarm_test_keyring_read();
        assert_eq!(answer, None, "a read that never answers is unreadable");
        assert!(
            elapsed >= KEYRING_READ_TIMEOUT,
            "the caller really waited out the bound, not a quick error: {elapsed:?}"
        );
        assert!(
            elapsed < KEYRING_READ_TIMEOUT + Duration::from_secs(3),
            "cut off inside the bound: {elapsed:?}"
        );
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_saved_account_file_answers_while_the_keychain_hangs() {
        arm_test_keyring_read(never_answered_keyring_read);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ACCOUNT_FILE_NAME);
        crate::test_env::with_var(ENV_ACCOUNT_FILE, Some(path.to_str().unwrap()), || {
            let stored = StoredAccount::from_secrets(&secrets());
            save_stored_account(&stored).unwrap();
            let started = std::time::Instant::now();
            let loaded = load_stored_account()
                .unwrap()
                .expect("the file answers while the keychain hangs");
            let elapsed = started.elapsed();
            disarm_test_keyring_read();
            assert_eq!(loaded.refresh_token, "refresh-secret");
            assert!(
                elapsed < KEYRING_READ_TIMEOUT + Duration::from_secs(3),
                "the open is not held up for the keychain: {elapsed:?}"
            );
        });
        disarm_test_keyring_read();
    }

    /// Two calls against a read that never answers share the one read and the one budget: about
    /// 5 seconds in total — never two stacked 5-second waits — and exactly one helper thread.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn two_calls_share_the_one_read_and_its_one_budget() {
        arm_test_keyring_read(never_answered_keyring_read);
        let spawns_before = TEST_KEYRING_READ_SPAWNS.with(|count| count.get());
        let started = std::time::Instant::now();
        let first = keyring_load();
        let second_started = std::time::Instant::now();
        let second = keyring_load();
        let second_elapsed = second_started.elapsed();
        let elapsed = started.elapsed();
        disarm_test_keyring_read();
        let spawns = TEST_KEYRING_READ_SPAWNS.with(|count| count.get()) - spawns_before;
        assert_eq!(first, None);
        assert_eq!(second, None);
        assert!(
            elapsed >= KEYRING_READ_TIMEOUT
                && elapsed < KEYRING_READ_TIMEOUT + Duration::from_secs(3),
            "two calls cost the one budget, not two: {elapsed:?}"
        );
        assert!(
            second_elapsed < Duration::from_secs(1),
            "the second call does not wait again: {second_elapsed:?}"
        );
        assert_eq!(spawns, 1, "exactly one helper thread started");
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_keychain_read_that_answers_in_time_is_used() {
        fn quick_read() -> Option<String> {
            Some("quick".into())
        }
        arm_test_keyring_read(quick_read);
        let answer = keyring_load();
        disarm_test_keyring_read();
        assert_eq!(answer.as_deref(), Some("quick"));
    }

    /// A read that answers inside its budget is forgotten, so the next read has its own budget:
    /// the two together may cost nearly twice the bound. Once one read times out, though, the
    /// second call after it does not wait again (the never-answering tests above prove that half).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_read_that_answers_in_time_does_not_share_its_budget_with_the_next_read() {
        arm_test_keyring_read(in_time_then_hanging_keyring_read);
        let started = std::time::Instant::now();
        let first = keyring_load();
        let second = keyring_load();
        let elapsed = started.elapsed();
        disarm_test_keyring_read();
        let twice = KEYRING_READ_TIMEOUT + KEYRING_READ_TIMEOUT;
        assert_eq!(first.as_deref(), Some("in-time"));
        assert_eq!(second, None);
        assert!(
            elapsed >= twice - Duration::from_secs(1),
            "the second read really had a fresh budget: {elapsed:?}"
        );
        assert!(
            elapsed < twice + Duration::from_secs(2),
            "two reads each stayed inside their own bound: {elapsed:?}"
        );
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_late_answer_from_before_a_save_is_dropped() {
        arm_test_keyring_read(save_generation_keyring_read);
        let first = keyring_load();
        assert_eq!(first, None, "the first read times out");
        // The write itself is refused in a test build; its generation bump is the behavior here.
        keyring_save("new-token");
        open_keyring_gate(&SAVE_READ_GATE);
        wait_for_test_keyring_read_answer();
        let answer = keyring_load();
        disarm_test_keyring_read();
        assert_eq!(
            answer.as_deref(),
            Some("new-token"),
            "the pre-save answer is dropped"
        );
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_late_answer_from_before_a_delete_is_dropped() {
        arm_test_keyring_read(delete_generation_keyring_read);
        let first = keyring_load();
        assert_eq!(first, None, "the first read times out");
        keyring_delete();
        open_keyring_gate(&DELETE_READ_GATE);
        wait_for_test_keyring_read_answer();
        let answer = keyring_load();
        disarm_test_keyring_read();
        assert_eq!(
            answer, None,
            "the pre-delete answer is dropped and the sign-in stays deleted"
        );
    }

    #[test]
    fn with_the_keychain_off_the_account_is_signed_out_and_the_os_is_not_called() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ACCOUNT_FILE_NAME);
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                assert_eq!(keyring_load(), None);
                assert!(!keyring_save("not stored"));
                keyring_delete();
                assert!(load_stored_account().unwrap().is_none(), "signed out");

                // The private file is not the keychain: it still works.
                let stored = StoredAccount::from_secrets(&secrets());
                save_stored_account(&stored).unwrap();
                let loaded = load_stored_account().unwrap().expect("file account");
                assert_eq!(loaded.refresh_token, "refresh-secret");
                clear_stored_account().unwrap();
                assert!(load_stored_account().unwrap().is_none());
            },
        );
    }

    #[test]
    fn a_briefly_refused_removal_is_retried() {
        let mut calls = 0;
        let outcome = remove_account_file_with_retries(std::path::Path::new("unused"), |_| {
            calls += 1;
            if calls < 3 {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "held open",
                ))
            } else {
                Ok(())
            }
        });
        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(calls, 3, "two brief refusals, then the removal itself");
    }

    /// A private file that cannot be deleted (its folder is read-only) is overwritten, so it no longer reads as
    /// a sign-in; one that cannot be overwritten either (read-only too) is reported, never taken as removed.
    #[cfg(unix)]
    #[test]
    fn forgetting_a_sign_in_that_cannot_be_deleted_overwrites_it_or_says_so() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &std::path::Path, mode: u32| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ACCOUNT_FILE_NAME);
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                save_stored_account(&StoredAccount::from_secrets(&secrets())).unwrap();
                mode(dir.path(), 0o555);
                let overwritten = forget_stored_account();
                let left = load_stored_account();
                mode(dir.path(), 0o755);
                assert!(
                    !matches!(left, Ok(Some(_))),
                    "the sign-in still reads back after the sign-out"
                );
                assert!(
                    overwritten.is_ok(),
                    "an overwritten file was reported as left"
                );

                save_stored_account(&StoredAccount::from_secrets(&secrets())).unwrap();
                mode(&path, 0o400);
                mode(dir.path(), 0o555);
                let stuck = forget_stored_account();
                let left = load_stored_account();
                mode(dir.path(), 0o755);
                mode(&path, 0o600);
                assert!(
                    matches!(left, Ok(Some(_))),
                    "the test could not make the file stick"
                );
                assert!(
                    stuck.is_err(),
                    "a sign-in that still reads back was reported as removed"
                );
                clear_stored_account().unwrap();
            },
        );
    }

    /// #4: the save is atomic — a temporary file plus a rename — so a reader during a write sees
    /// the old sign-in whole or the new one whole, never a truncated or torn file. Large tokens
    /// widen the write window so a truncate-then-write save is caught within the iterations.
    /// Positive control: every non-empty read the test makes parses as one whole account.
    #[test]
    fn a_reader_during_a_write_never_sees_a_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_var_scoped(ENV_ACCOUNT_FILE, Some(path.to_str().unwrap()), || {
            let big_a = "a".repeat(1_000_000);
            let big_b = "b".repeat(1_000_000);
            let first = StoredAccount::from_secrets(&AccountSecrets {
                server_url: "http://localhost:3008".into(),
                access_token: big_a,
                refresh_token: "refresh-a".into(),
                access_expires_at_unix: 4_000_000_000,
                user_id: "user-1".into(),
                email: None,
                offline: false,
                practice: true,
            });
            let mut second = first.clone();
            second.access_token = big_b.clone();
            save_stored_account(&first).unwrap();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let writer_stop = stop.clone();
            let writer = std::thread::spawn(move || {
                crate::test_env::inherit_write_scope();
                let mut flip = false;
                while !writer_stop.load(std::sync::atomic::Ordering::SeqCst) {
                    let account = if flip { &second } else { &first };
                    save_stored_account(account).unwrap();
                    flip = !flip;
                }
            });
            let mut partial = 0usize;
            let mut reads = 0usize;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                reads += 1;
                // N4: discriminates on Windows only; the remove was cfg(windows).
                // A missing file is a failure too, never a skip — with the
                // remove-then-rename save this read found no file at all, and a daemon
                // reading in that window saw nobody signed in and exited on a same-owner
                // refresh.
                let raw = match std::fs::read(&path) {
                    Ok(raw) => raw,
                    Err(_) => {
                        partial += 1;
                        continue;
                    }
                };
                // No erase happens in this test — only saves. An EMPTY file is already the torn
                // state of a truncate-then-write save (the window #4's same-owner refresh hits:
                // the read answers None and the daemon would exit for nothing), a partial file
                // is the other half of it.
                let text = String::from_utf8_lossy(&raw);
                if raw.is_empty() || serde_json::from_str::<serde_json::Value>(&text).is_err() {
                    partial += 1;
                }
            }
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            writer.join().unwrap();
            assert!(reads > 100, "the reader really read: {reads}");
            assert_eq!(partial, 0, "partial reads seen: positive control failed");
        });
    }

    /// The ruling: zero bytes is a READ ERROR, never a nobody — the in-place
    /// truncate-then-write fallback leaves exactly that on a torn read (common on Windows:
    /// ACCESS_DENIED on the rename), and reading it as signed-out would exit the daemon on a
    /// same-owner refresh. Positive control: the sentinel is nobody, a real account reads.
    #[test]
    fn zero_bytes_is_a_read_error_never_a_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                std::fs::write(&path, "").unwrap();
                assert!(
                    load_stored_account().is_err(),
                    "zero bytes is a read error, never nobody"
                );
                std::fs::write(&path, "not json").unwrap();
                assert!(
                    load_stored_account().is_err(),
                    "the undecodable file is a read error too"
                );
                // positive controls: the sentinel is a definite nobody; a real account reads
                std::fs::write(&path, SIGNED_OUT_SENTINEL).unwrap();
                assert!(
                    matches!(load_stored_account(), Ok(None)),
                    "the sentinel is the definite nobody"
                );
                save_stored_account(&StoredAccount::from_secrets(&secrets())).unwrap();
                assert!(load_stored_account().unwrap().is_some());
            },
        );
    }

    /// The ruling: a sign-out whose remove fails leaves the explicit sentinel — a definite
    /// nobody that decodes as nobody — never zero bytes.
    /// #648 seam safety: the in-memory keychain is always disarmed at the end, even when
    /// the test fails — a process-wide setting is restored on every path.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    struct MemoryKeyringReset;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    impl Drop for MemoryKeyringReset {
        fn drop(&mut self) {
            disarm_memory_keyring();
        }
    }

    /// #648: the write-failure hooks are process-wide; every test that arms one disarms both
    /// at the end, even when the test fails — a leaked hook would fail every later save in
    /// every later test of the process.
    #[cfg(test)]
    struct TestFlagsReset;
    #[cfg(test)]
    impl Drop for TestFlagsReset {
        fn drop(&mut self) {
            use std::sync::atomic::Ordering;
            FAIL_ATOMIC_FOR_TEST.store(false, Ordering::SeqCst);
            FAIL_ACCOUNT_REMOVE_FOR_TEST.store(false, Ordering::SeqCst);
        }
    }

    fn stored_user(server: &str, user: &str) -> StoredAccount {
        StoredAccount {
            server_url: server.to_owned(),
            access_token: format!("access-{user}"),
            refresh_token: format!("refresh-{user}"),
            access_expires_at_unix: 0,
            user_id: user.to_owned(),
            email: None,
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        }
    }

    /// The memory keychain is a test seam for one test, never process-wide state: arming it
    /// in one thread leaves another thread's keychain-off read empty.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_memory_keychain_is_local_to_the_arming_thread() {
        let _reset = MemoryKeyringReset;
        arm_memory_keyring();
        assert!(keyring_save("thread-secret"), "the seam is armed");
        let seen = std::thread::spawn(keyring_load).join().unwrap();
        assert_eq!(seen, None, "the seam leaked into another thread");
        assert_eq!(keyring_load().as_deref(), Some("thread-secret"));
    }

    /// #648 box 1: the sign-in file save failed after the keychain was already updated —
    /// the divergence end-state is the keychain holding the new sign-in and the file,
    /// unchanged, still holding the old one. The server's shared view must follow the
    /// keychain within a bounded time, never stay pinned to the file's old stamp forever.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_shared_view_follows_the_keychain_when_the_file_fell_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        let _keyring_reset = MemoryKeyringReset;
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                arm_memory_keyring();
                let amy = stored_user("https://api.buwiz.com", "user-amy");
                save_stored_account(&amy).unwrap();
                let first = load_stored_account_shared().unwrap().expect("signed in");
                assert_eq!(
                    first.user_id, "user-amy",
                    "positive control: the save is read"
                );
                // The divergence: the keychain was updated, the file write failed — the file
                // keeps the old sign-in byte for byte, stamp included.
                let brenda = stored_user("https://api.buwiz.com", "user-brenda");
                assert!(keyring_save(&brenda.encode().unwrap()));
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
                loop {
                    let view = load_stored_account_shared().unwrap().expect("signed in");
                    if view.user_id == "user-brenda" {
                        return;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the shared view stayed pinned to the file's old sign-in user-amy"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
            },
        );
    }

    /// #648 box 2: the mechanism itself — the content key changes for a same-length rewrite,
    /// with size, mtime and ctime playing no part. (The stat-level test was cut in review:
    /// ctime cannot be held fixed, so it passed on unix main for the wrong reason.)
    #[test]
    fn the_content_cache_key_changes_for_a_same_length_rewrite() {
        let original = b"user-aa-payload-of-some-length".as_slice();
        let mut rewritten = original.to_vec();
        rewritten[5] = b'b';
        rewritten[6] = b'b';
        assert_eq!(original.len(), rewritten.len(), "same length");
        assert_ne!(
            content_cache_key(original),
            content_cache_key(&rewritten),
            "the content key sees the rewrite with no stat involved"
        );
        assert_eq!(
            content_cache_key(original),
            content_cache_key(original),
            "and is stable for unchanged content"
        );
    }

    /// #648 round 3, item 5: a keychain-only sign-in is cache-shaped the same before and
    /// after its sign-out (no file either way), so without sign-out invalidating the shared
    /// read's cache it outlives the sign-out by the cache's bounded life. Sign-out invalidates
    /// immediately: the next shared read is signed out at once, never a second later.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn sign_out_invalidates_the_shared_read_cache_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                arm_memory_keyring();
                let _keyring_guard = MemoryKeyringReset;
                invalidate_shared_cache();
                let stored = stored_user("https://api.buwiz.com", "user-amy");
                // Keychain-only: the raw sign-in lives in the keychain, no file at all.
                assert!(keyring_save(&stored.encode().unwrap()));
                assert!(!path.exists(), "no file — the sign-in is keychain-only");
                let first = load_stored_account_shared().unwrap();
                assert!(first.is_some(), "the keychain-only sign-in reads");
                forget_stored_account().unwrap();
                let after = load_stored_account_shared().unwrap();
                assert!(
                    after.is_none(),
                    "the shared read serves the sign-in AFTER its sign-out — the cache was never invalidated"
                );
            },
        );
    }

    /// #648: the per-writer ruling, fail-closed direction — an unconditional save whose lock
    /// cannot be taken errors and writes nothing — a directory sits where the lock file must open.
    #[test]
    fn a_plain_save_without_its_lock_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let lock_path = dir.path().join("account.json.lock");
                std::fs::remove_file(&lock_path).ok();
                std::fs::create_dir(&lock_path).unwrap();
                let result = save_stored_account(&StoredAccount {
                    server_url: "https://buwiz.example.test".into(),
                    access_token: "access-1".into(),
                    refresh_token: "refresh-1".into(),
                    access_expires_at_unix: 1_000,
                    user_id: "user-1".into(),
                    email: None,
                    practice: false,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: 0,
                });
                assert!(result.is_err(), "the save fails closed: {result:?}");
                assert!(
                    load_stored_account().unwrap().is_none(),
                    "nothing was written without the lock"
                );
            },
        );
    }

    /// #648: the per-writer ruling, fail-safe direction — sign-out MUST succeed even when the
    /// lock cannot be taken: fail safe is signed OUT, and a jammed lock must never keep the
    /// account signed in.
    #[test]
    fn sign_out_succeeds_even_when_the_lock_cannot_be_taken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                save_stored_account(&StoredAccount {
                    server_url: "https://buwiz.example.test".into(),
                    access_token: "access-1".into(),
                    refresh_token: "refresh-1".into(),
                    access_expires_at_unix: 1_000,
                    user_id: "user-1".into(),
                    email: None,
                    practice: false,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: 0,
                })
                .unwrap();
                let lock_path = dir.path().join("account.json.lock");
                std::fs::remove_file(&lock_path).ok();
                std::fs::create_dir(&lock_path).unwrap();
                forget_stored_account()
                    .expect("sign-out succeeds without the lock — fail safe is signed out");
                assert!(
                    !sign_in_reads_back(),
                    "the sign-in is gone even though the lock could not be taken"
                );
            },
        );
    }

    /// #648: a compare-and-save whose lock cannot be taken FAILS — error returned, nothing
    /// written — because a check outside the lock is exactly the race the lock closes.
    #[test]
    fn a_compare_and_save_without_its_lock_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let amy = stored_user("https://api.buwiz.com", "user-amy");
                save_stored_account(&amy).unwrap();
                let before = std::fs::read_to_string(&path).unwrap();
                // A directory where the lock file must open: the open fails, so the lock
                // cannot be taken.
                let lock_path = dir.path().join("account.json.lock");
                std::fs::remove_file(&lock_path).ok();
                std::fs::create_dir(&lock_path).unwrap();
                let rotated = stored_user("https://api.buwiz.com", "user-amy");
                let result = save_stored_account_if("user-amy", "https://api.buwiz.com", &rotated);
                assert!(
                    result.is_err(),
                    "the compare-and-save without its lock fails: {result:?}"
                );
                assert_eq!(
                    std::fs::read_to_string(&path).unwrap(),
                    before,
                    "nothing is written without the lock"
                );
                std::fs::remove_dir(&lock_path).unwrap();
                // Positive control: lockable again, the same save writes.
                let written =
                    save_stored_account_if("user-amy", "https://api.buwiz.com", &rotated).unwrap();
                assert!(written, "the save writes once the lock can be taken");
            },
        );
    }

    /// #648 box 8: while a save holds the account-file lock — here parked just before its
    /// rename — a sign-out cannot even begin its removal. Without the lock the sign-out
    /// completes inside the pause; with it the sign-out finishes only after the save, and
    /// then removes what the save wrote, so the sign-in never comes back.
    #[test]
    fn a_save_finishing_after_sign_out_never_resurrects_the_sign_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let amy = stored_user("https://api.buwiz.com", "user-amy");
                save_stored_account(&amy).unwrap();
                let parked = std::sync::Arc::new(std::sync::Barrier::new(2));
                let release = std::sync::Arc::new(std::sync::Barrier::new(2));
                let _pause_reset = RenamePauseReset;
                *RENAME_PAUSE_FOR_TEST
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some((path.clone(), parked.clone(), release.clone()));
                let writer = std::thread::spawn(|| {
                    crate::test_env::inherit_write_scope();
                    let brenda = stored_user("https://api.buwiz.com", "user-brenda");
                    save_stored_account(&brenda)
                });
                parked.wait();
                let sign_out_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let done_in_thread = sign_out_done.clone();
                let sign_out = std::thread::spawn(move || {
                    crate::test_env::inherit_write_scope();
                    let forgotten = forget_stored_account();
                    done_in_thread.store(true, std::sync::atomic::Ordering::SeqCst);
                    forgotten
                });
                // While the writer is parked the lock is HELD. Give the sign-out long enough
                // that, unlocked, it would surely have finished its removal by now.
                std::thread::sleep(std::time::Duration::from_millis(300));
                assert!(
                    !sign_out_done.load(std::sync::atomic::Ordering::SeqCst),
                    "the sign-out finished while the save held the lock — nothing stops it                      removing the file out from under the rename"
                );
                release.wait();
                let saved = writer.join().unwrap();
                let forgotten = sign_out.join().unwrap();
                assert!(saved.is_ok(), "the parked save completes: {saved:?}");
                assert!(forgotten.is_ok(), "the sign-out completes: {forgotten:?}");
                assert!(
                    !path.exists(),
                    "the sign-in file is back after the sign-out: the save resurrected it"
                );
            },
        );
    }

    /// #648 box 8, the ordering after it: a rotation save started after the sign-out finished
    /// writes nothing — the disk check inside the locked section sees nobody and refuses.
    #[test]
    fn a_late_rotation_save_after_sign_out_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let amy = stored_user("https://api.buwiz.com", "user-amy");
                save_stored_account(&amy).unwrap();
                forget_stored_account().unwrap();
                assert!(!path.exists(), "positive control: signed out");
                let rotated = stored_user("https://api.buwiz.com", "user-amy");
                let written =
                    save_stored_account_if("user-amy", "https://api.buwiz.com", &rotated).unwrap();
                assert!(!written, "the save refused: nobody is signed in");
                assert!(
                    !path.exists(),
                    "the late rotation never brings the sign-in back"
                );
                // Positive control: still signed in, the same save writes.
                save_stored_account(&amy).unwrap();
                let written =
                    save_stored_account_if("user-amy", "https://api.buwiz.com", &rotated).unwrap();
                assert!(written, "the save writes while the sign-in stands");
                // Another user's rotation never writes over amy.
                let other = stored_user("https://api.buwiz.com", "user-brenda");
                let written =
                    save_stored_account_if("user-brenda", "https://api.buwiz.com", &other).unwrap();
                assert!(!written, "another user's late rotation is refused");
            },
        );
    }

    /// #648 box 7: a fresh `.write-` temp another process may still be writing is never swept
    /// on pid evidence alone — across a sandbox boundary a live pid reads exactly like a dead
    /// one. Only the process's own temps and temps an hour old are taken.
    #[test]
    fn a_fresh_temp_of_a_pid_that_looks_dead_is_never_swept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let amy = stored_user("https://api.buwiz.com", "user-amy");
                // A leftover temp of a process this one cannot see — fresh, so it may be
                // in-flight right now. pid 999999 reads dead on any host, which is exactly
                // what a live cross-sandbox pid looks like too.
                let temp = dir.path().join("account.json.write-999999");
                std::fs::write(&temp, b"in-flight").unwrap();
                save_stored_account(&amy).unwrap();
                assert!(
                    temp.exists(),
                    "a fresh temp of a possibly-live process was swept as if dead"
                );
                // Positive control: an hour old, the same temp is swept.
                let file = std::fs::OpenOptions::new().write(true).open(&temp).unwrap();
                file.set_modified(
                    std::time::SystemTime::now() - std::time::Duration::from_secs(7200),
                )
                .unwrap();
                drop(file);
                save_stored_account(&amy).unwrap();
                assert!(!temp.exists(), "an hour-old temp is swept");
            },
        );
    }

    #[test]
    fn a_sign_out_whose_remove_fails_leaves_the_sentinel() {
        use std::sync::atomic::Ordering;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let _flags_reset = TestFlagsReset;
                save_stored_account(&StoredAccount::from_secrets(&secrets())).unwrap();
                FAIL_ACCOUNT_REMOVE_FOR_TEST.store(true, Ordering::SeqCst);
                let forgotten = forget_stored_account();
                FAIL_ACCOUNT_REMOVE_FOR_TEST.store(false, Ordering::SeqCst);
                let _ = forgotten;
                let left = std::fs::read_to_string(&path).unwrap();
                assert_eq!(
                    left, SIGNED_OUT_SENTINEL,
                    "the remove failing leaves the sentinel, never zero bytes"
                );
                assert!(
                    matches!(load_stored_account(), Ok(None)),
                    "the sentinel reads as the definite nobody"
                );
            },
        );
    }

    /// S1: the sign-out's sentinel overwrite falls back in place even when the atomic write
    /// fails for a NON-permission reason (the hook's full disk) — otherwise the old account
    /// file would stay and the user would still be signed in after signing out.
    #[test]
    fn a_sign_out_falls_back_to_the_sentinel_on_any_atomic_failure() {
        use std::sync::atomic::Ordering;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let _flags_reset = TestFlagsReset;
                save_stored_account(&StoredAccount::from_secrets(&secrets())).unwrap();
                FAIL_ATOMIC_FOR_TEST.store(true, Ordering::SeqCst);
                FAIL_ACCOUNT_REMOVE_FOR_TEST.store(true, Ordering::SeqCst);
                let _ = forget_stored_account();
                let left = std::fs::read_to_string(&path).unwrap();
                assert_eq!(
                    left, SIGNED_OUT_SENTINEL,
                    "the overwrite lands as the sentinel even when the atomic write fails —                      the old account must not stay"
                );
            },
        );
    }

    /// #816 review: the revoked mark is cleared only after the new sign-in is durable. If that
    /// save fails, the old revoked credential on disk must still answer signed out, never signed in.
    #[test]
    fn a_failed_new_sign_in_save_leaves_the_revoked_mark_in_force() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                struct FlagReset;
                impl Drop for FlagReset {
                    fn drop(&mut self) {
                        FAIL_ATOMIC_FOR_TEST.store(false, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                let _reset = FlagReset;
                let revoked = StoredAccount::from_secrets(&secrets());
                save_stored_account(&revoked).unwrap();
                remember_revoked_sign_in(
                    "http://localhost:3008",
                    &revoked.user_id,
                    &revoked.refresh_token,
                )
                .unwrap();
                assert!(load_stored_account().unwrap().is_none());

                let mut newer = revoked.clone();
                newer.refresh_token = "refresh-newer".into();
                FAIL_ATOMIC_FOR_TEST.store(true, std::sync::atomic::Ordering::SeqCst);
                assert!(save_stored_account(&newer).is_err());
                FAIL_ATOMIC_FOR_TEST.store(false, std::sync::atomic::Ordering::SeqCst);

                assert!(
                    revoked_file_path().is_file(),
                    "the failed save cleared the revoked mark first"
                );
                assert!(
                    load_stored_account().unwrap().is_none(),
                    "the revoked credential still on disk read back as a sign-in"
                );
            },
        );
    }

    /// N5: the atomic write failing with anything but a permission refusal — a FULL DISK,
    /// simulated through the test hook — must leave the live file UNTOUCHED. On the base
    /// behavior the in-place fallback ran on any error: it truncated the live file and then
    /// failed, destroying the sign-in.
    #[test]
    fn a_failed_atomic_save_leaves_the_live_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_var_scoped(ENV_ACCOUNT_FILE, Some(path.to_str().unwrap()), || {
            let stored = StoredAccount::from_secrets(&secrets());
            save_stored_account(&stored).unwrap();
            let before = std::fs::read(&path).unwrap();
            assert!(!before.is_empty(), "positive control: the sign-in exists");
            let mut other = stored.clone();
            other.access_token = "access-other".into();
            other.refresh_token = "refresh-other".into();
            let _flags_reset = TestFlagsReset;
            FAIL_ATOMIC_FOR_TEST.store(true, std::sync::atomic::Ordering::SeqCst);
            let result = save_stored_account(&other);
            FAIL_ATOMIC_FOR_TEST.store(false, std::sync::atomic::Ordering::SeqCst);
            assert!(result.is_err(), "the full disk is reported");
            let after = std::fs::read(&path).unwrap();
            assert_eq!(
                before, after,
                "the live file is UNTOUCHED — the base behavior truncated it and then failed"
            );
        });
    }

    #[cfg(unix)]
    fn foreign_live_pid() -> u32 {
        std::os::unix::process::parent_id()
    }

    #[cfg(windows)]
    fn foreign_live_process() -> std::process::Child {
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a live foreign process")
    }

    #[cfg(not(any(unix, windows)))]
    fn foreign_live_pid() -> u32 {
        1
    }

    /// N10: sign-out removes the atomic save's temporary files with the sign-in — they hold
    /// the same refresh token — and a save sweeps whatever an earlier crashed write left.
    #[test]
    fn sign_out_removes_the_write_temporary_files_and_a_save_sweeps_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        crate::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (ENV_ACCOUNT_FILE, Some(path.to_str().unwrap())),
            ],
            || {
                let stored = StoredAccount::from_secrets(&secrets());
                save_stored_account(&stored).unwrap();
                // a crashed write's leftover, refresh token and all
                let leftover = dir.path().join("account.json.write-99999");
                std::fs::write(&leftover, b"refresh-secret").unwrap();
                clear_stored_account().unwrap();
                assert!(!leftover.exists(), "sign-out removes the write temp");
                assert!(!path.exists(), "positive control: the sign-in is gone");
                // and the next save sweeps a stale leftover again — an hour old, since a
                // fresh one may still be in flight in a process this one cannot see (#648)
                std::fs::write(&leftover, b"refresh-secret").unwrap();
                let aged = std::fs::OpenOptions::new()
                    .write(true)
                    .open(&leftover)
                    .unwrap();
                aged.set_modified(
                    std::time::SystemTime::now() - std::time::Duration::from_secs(7200),
                )
                .unwrap();
                drop(aged);
                save_stored_account(&stored).unwrap();
                assert!(
                    !leftover.exists(),
                    "a save sweeps the stale write temp first"
                );
                assert!(path.is_file(), "positive control: the save itself landed");
                // #6: a live foreign process's in-flight temp survives a save — the sweep is
                // pid-scoped. On Unix the parent pid is alive and never the pid the save stamps;
                // on Windows a sleeping child stays alive across the assertion.
                #[cfg(not(windows))]
                let foreign_pid = foreign_live_pid();
                #[cfg(windows)]
                let mut foreign_process = foreign_live_process();
                #[cfg(windows)]
                let foreign_pid = foreign_process.id();
                let foreign = dir.path().join(format!("account.json.write-{foreign_pid}"));
                std::fs::write(&foreign, b"refresh-secret").unwrap();
                save_stored_account(&stored).unwrap();
                assert!(
                    foreign.exists(),
                    "a live foreign temp survives a save: the sweep is pid-scoped"
                );
                let _ = std::fs::remove_file(&foreign);
                #[cfg(windows)]
                {
                    let _ = foreign_process.kill();
                    let _ = foreign_process.wait();
                }
            },
        );
    }
}
