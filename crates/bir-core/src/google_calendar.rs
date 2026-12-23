//! Google Calendar synchronization for profile-specific BIR filing deadlines.

use crate::calendar_rules::{DeadlineKind, DeadlinePeriod, DeadlineResolver};
use crate::db::{CalendarEventLink, Database, ProfileCalendarLink};
use crate::forms::{FilingStatus, FormDraftSummary};
use crate::lock_timing;
use crate::profile::TaxpayerProfile;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use thiserror::Error;

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
const CALENDAR_API: &str = "https://www.googleapis.com/calendar/v3";
const CALENDAR_SCOPE: &str = "https://www.googleapis.com/auth/calendar.app.created https://www.googleapis.com/auth/userinfo.email";
#[cfg(not(target_os = "android"))]
const KEYCHAIN_SERVICE: &str = "dev.goldcoders.ebirforms.google-calendar";
/// #527: the keychain entry is scoped to the signed-in account, never device-wide. The
/// account part carries the owner's origin and user id, so one account's calendar connection
/// can neither be read nor overwritten under another. With nobody signed in there is no
/// entry at all: connect, sync and disconnect fail closed.
fn keychain_account() -> Result<String, anyhow::Error> {
    let owner = crate::account_session::stored_owner().ok_or_else(|| {
        anyhow::anyhow!(
            "Google Calendar needs a signed-in account: the connection is kept per account"
        )
    })?;
    Ok(keychain_account_for(&owner))
}

/// The keychain account of one owner. Hex, never a sanitising map: `u_1` and `u-1` are
/// different accounts and must never share an entry, and hex of the bytes cannot collide.
fn keychain_account_for(owner: &crate::account_session::OwnerKey) -> String {
    format!(
        "oauth-{}-{}",
        hex::encode(&owner.origin),
        hex::encode(&owner.user_id)
    )
}

/// The session a calendar action belongs to: the owner and epoch read together when it
/// started. A sign-out or another account's sign-in ends the binding, and the action —
/// a connect's save, a sync tick — refuses or drops its writes rather than landing in the
/// next account's entry or room.
#[derive(Clone)]
pub struct CalendarBinding {
    pub owner: Option<crate::account_session::OwnerKey>,
    pub epoch: u64,
}

impl CalendarBinding {
    pub fn capture() -> Self {
        CalendarBinding {
            owner: crate::account_session::stored_owner(),
            epoch: crate::session_epoch::current(),
        }
    }

    /// True while the session this was captured from is still the live one.
    pub fn holds(&self) -> bool {
        crate::account_session::stored_owner() == self.owner
            && crate::session_epoch::current() == self.epoch
    }
}
const CONNECTED_EMAIL_SETTING: &str = "google_calendar_connected_email";
pub(crate) const FORM_SELECTION_SETTING_PREFIX: &str = "google_calendar_form_selection:";

#[derive(Debug, Error)]
#[error("Google Calendar resource was not found")]
struct CalendarResourceNotFound;

#[derive(Clone, Serialize, Deserialize)]
pub struct GoogleCalendarCredential {
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_unix: i64,
}
impl_pii_format!(GoogleCalendarCredential, email, access_token, refresh_token);

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleCalendarConnection {
    pub configured: bool,
    pub connected_email: Option<String>,
}
impl_pii_format!(GoogleCalendarConnection, connected_email);

impl GoogleCalendarConnection {
    /// The per-profile Calendar UI is useful only after the release contains
    /// Google OAuth credentials and the user has connected a Calendar account
    /// from Settings. Email-receipt OAuth is a separate integration and must
    /// not make the Calendar tab appear.
    pub fn profile_calendar_available(&self) -> bool {
        self.configured
            && self
                .connected_email
                .as_deref()
                .is_some_and(|email| !email.trim().is_empty())
    }
}

/// Which Forms Set entries feed a profile's Google calendar by default.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CalendarFormPreset {
    /// Every active form in the yearly Forms Sets (current behavior).
    #[default]
    AllForms,
    /// Only forms whose official filing frequency recurs (monthly, quarterly,
    /// annual). Event-driven forms such as one-time registrations are left
    /// off the calendar unless manually included.
    RecurringOnly,
}

impl CalendarFormPreset {
    fn allows(self, form_code: &str) -> bool {
        match self {
            CalendarFormPreset::AllForms => true,
            CalendarFormPreset::RecurringOnly => crate::forms::registry::find_form(form_code)
                .map(|definition| {
                    !matches!(
                        definition.frequency,
                        crate::forms::FilingFrequency::OpenEnded
                    )
                })
                // Custom codes have no official frequency; fail closed under
                // the recurring preset and let a manual include rescue them.
                .unwrap_or(false),
        }
    }
}

/// Per-profile choice of which forms produce Google Calendar events.
///
/// The preset supplies the default; manual lists override it per form code.
/// An exclude always wins over an include.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarFormSelection {
    #[serde(default)]
    pub preset: CalendarFormPreset,
    #[serde(default)]
    pub manual_include: Vec<String>,
    #[serde(default)]
    pub manual_exclude: Vec<String>,
}

impl CalendarFormSelection {
    pub fn allows(&self, form_code: &str) -> bool {
        if self.manual_exclude.iter().any(|code| code == form_code) {
            return false;
        }
        if self.manual_include.iter().any(|code| code == form_code) {
            return true;
        }
        self.preset.allows(form_code)
    }

    pub fn is_overridden(&self, form_code: &str) -> bool {
        self.manual_include.iter().any(|code| code == form_code)
            || self.manual_exclude.iter().any(|code| code == form_code)
    }

    /// Flip one form's effective state, recording a manual override only when
    /// the desired state differs from what the preset already produces.
    pub fn toggle(&mut self, form_code: &str) {
        let turn_on = !self.allows(form_code);
        self.manual_include.retain(|code| code != form_code);
        self.manual_exclude.retain(|code| code != form_code);
        let preset_allows = self.preset.allows(form_code);
        if turn_on && !preset_allows {
            self.manual_include.push(form_code.to_string());
            self.manual_include.sort();
        } else if !turn_on && preset_allows {
            self.manual_exclude.push(form_code.to_string());
            self.manual_exclude.sort();
        }
    }

    /// Switch presets and drop overrides made redundant by the new default.
    pub fn set_preset(&mut self, preset: CalendarFormPreset) {
        self.preset = preset;
        self.manual_include.retain(|code| !preset.allows(code));
        self.manual_exclude.retain(|code| preset.allows(code));
    }

    pub fn clear_overrides(&mut self) {
        self.manual_include.clear();
        self.manual_exclude.clear();
    }
}

pub fn calendar_form_selection(db: &Database, tin: &str) -> CalendarFormSelection {
    db.get_setting(&format!("{FORM_SELECTION_SETTING_PREFIX}{tin}"))
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

pub fn save_calendar_form_selection(
    db: &Database,
    tin: &str,
    selection: &CalendarFormSelection,
) -> Result<(), anyhow::Error> {
    db.set_setting(
        &format!("{FORM_SELECTION_SETTING_PREFIX}{tin}"),
        &serde_json::to_string(selection)?,
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarSyncReport {
    pub inserted: usize,
    pub updated: usize,
    pub deleted: usize,
    pub unchanged: usize,
    pub excluded_undated: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DesiredCalendarEvent {
    pub obligation_key: String,
    pub taxable_year: u16,
    pub form_code: String,
    pub period_label: String,
    pub content_hash: String,
    pub body: Value,
}

pub fn google_calendar_configuration() -> GoogleCalendarConnection {
    GoogleCalendarConnection {
        configured: google_oauth_is_configured(),
        connected_email: load_credentials().ok().map(|credentials| credentials.email),
    }
}

pub fn google_calendar_connection_from_db(db: &Database) -> GoogleCalendarConnection {
    GoogleCalendarConnection {
        configured: google_oauth_is_configured(),
        connected_email: db
            .get_setting(CONNECTED_EMAIL_SETTING)
            .ok()
            .flatten()
            .filter(|email| !email.trim().is_empty()),
    }
}

pub fn connect_google_calendar_account(db: Arc<Mutex<Database>>) -> Result<String, anyhow::Error> {
    connect_google_calendar_account_with(db, start_calendar_oauth_flow)
}

/// The connect with its browser wait chosen by the caller (the tests' fake answers at once,
/// flipping the sign-in mid-wait). The account is captured BEFORE the wait: the browser sits
/// open for minutes, and a sign-out or another account's sign-in in that window ends the
/// session the connect belongs to — the credential is then refused, never saved into the
/// next account's keychain entry.
fn connect_google_calendar_account_with(
    db: Arc<Mutex<Database>>,
    flow: impl FnOnce() -> Result<GoogleCalendarCredential, anyhow::Error>,
) -> Result<String, anyhow::Error> {
    let binding = CalendarBinding::capture();
    let credentials = flow().map_err(external_calendar_error)?;
    if !binding.holds() {
        return Err(anyhow::anyhow!(
            "The account changed while the Google sign-in was open; nothing was connected. Try the connect again."
        ));
    }
    save_credentials(&credentials)?;
    let persist_result = lock_timing::lock(&db)
        .map_err(|_| anyhow::anyhow!("Database lock poisoned"))
        .and_then(|db| {
            db.set_setting(CONNECTED_EMAIL_SETTING, &credentials.email)
                .map_err(Into::into)
        });
    if let Err(error) = persist_result {
        let rollback = delete_credentials();
        return match rollback {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(anyhow::anyhow!(
                "{}",
                crate::logging::redact_external_text_for_log(&format!(
                    "Failed to save the connected Google account ({error}); credential rollback also failed ({rollback_error})"
                ))
            )),
        };
    }
    Ok(credentials.email)
}

pub fn disconnect_google_calendar_account(db: Arc<Mutex<Database>>) -> Result<(), anyhow::Error> {
    let credentials = load_credentials().ok();
    delete_credentials()?;
    let delete_result = lock_timing::lock(&db)
        .map_err(|_| anyhow::anyhow!("Database lock poisoned"))
        .and_then(|db| {
            db.delete_setting(CONNECTED_EMAIL_SETTING)
                .map_err(Into::into)
        });
    match delete_result {
        Ok(()) => Ok(()),
        Err(error) => {
            let rollback = credentials
                .as_ref()
                .map(save_credentials)
                .transpose()
                .map(|_| ());
            match rollback {
                Ok(()) => Err(error),
                Err(rollback_error) => Err(anyhow::anyhow!(
                    "{}",
                    crate::logging::redact_external_text_for_log(&format!(
                        "Failed to clear the connected Google account ({error}); credential rollback also failed ({rollback_error})"
                    ))
                )),
            }
        }
    }
}

pub fn default_profile_calendar_name(profile: &TaxpayerProfile) -> String {
    let tin = profile.tin.full();
    let suffix = tin
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>();
    format!("Buwiz Forms - {} (...{})", profile.full_name, suffix)
}

/// Makes a Google calendar for the profile, links it, and syncs it once. Nothing calls it in the app today (the old
/// shell did); a caller passes the stop of the engine it runs for, as every sync takes one: `stop` is checked before
/// the calendar is made and before each request of the first sync. A first sync cut short keeps the link (the
/// calendar is made and linked), and the worker's next sync finishes it.
pub fn create_profile_calendar(
    db: Arc<Mutex<Database>>,
    tin: &str,
    requested_name: Option<&str>,
    stop: &dyn Fn() -> bool,
) -> Result<CalendarSyncReport, anyhow::Error> {
    if stop() {
        return Err(anyhow::anyhow!(
            "Not linking the Google calendar: Buwiz Forms is ending"
        ));
    }
    let profile = {
        let db = lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
        if db.get_profile_calendar_link(tin)?.is_some() {
            return Err(anyhow::anyhow!(
                "This profile already has a linked Google Calendar"
            ));
        }
        db.get_profile(tin)?
            .ok_or_else(|| anyhow::anyhow!("Profile not found"))?
    };
    let calendar_name = requested_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_profile_calendar_name(&profile));

    let mut client = GoogleCalendarClient::new().map_err(external_calendar_error)?;
    let calendar_id = client
        .create_calendar(&calendar_name)
        .map_err(external_calendar_error)?;
    let link = ProfileCalendarLink {
        profile_tin: tin.to_string(),
        google_calendar_id: calendar_id,
        calendar_name,
        enabled: true,
        last_synced_at: None,
        last_error: None,
    };
    let save_result = {
        let db = lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
        db.save_profile_calendar_link(&link)
    };
    if let Err(error) = save_result {
        let rollback = client.delete_calendar(&link.google_calendar_id);
        return match rollback {
            Ok(()) => Err(error.into()),
            Err(rollback_error) => Err(anyhow::anyhow!(
                "{}",
                crate::logging::redact_external_text_for_log(&format!(
                    "Failed to save the calendar link ({error}); also failed to remove the newly created Google calendar ({rollback_error})"
                ))
            )),
        };
    }
    match sync_profile_calendar_until(db.clone(), tin, stop, &CalendarBinding::capture()) {
        Ok((report, _stopped)) => Ok(report),
        Err(error) => {
            let rollback_remote = client.delete_calendar(&link.google_calendar_id);
            let rollback_local = lock_timing::lock(&db)
                .map_err(|_| anyhow::anyhow!("Database lock poisoned"))
                .and_then(|db| db.delete_profile_calendar_link(tin).map_err(Into::into));
            match (rollback_remote, rollback_local) {
                (Ok(()), Ok(())) => Err(error),
                (remote, local) => Err(anyhow::anyhow!(
                    "{}",
                    crate::logging::redact_external_text_for_log(&format!(
                        "Initial calendar sync failed ({error}); rollback was incomplete (remote: {}; local: {})",
                        rollback_result_label(&remote),
                        rollback_result_label(&local)
                    ))
                )),
            }
        }
    }
}

pub fn unlink_profile_calendar(db: Arc<Mutex<Database>>, tin: &str) -> Result<(), anyhow::Error> {
    let db = lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
    db.delete_profile_calendar_link(tin)?;
    Ok(())
}

pub fn delete_profile_calendar(db: Arc<Mutex<Database>>, tin: &str) -> Result<(), anyhow::Error> {
    let link = {
        let db = lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
        db.get_profile_calendar_link(tin)?
            .ok_or_else(|| anyhow::anyhow!("No linked Google Calendar"))?
    };
    let mut client = GoogleCalendarClient::new().map_err(external_calendar_error)?;
    if let Err(error) = client.delete_calendar(&link.google_calendar_id)
        && !is_resource_not_found(&error)
    {
        return Err(external_calendar_error(error));
    }
    unlink_profile_calendar(db, tin)
}

/// What [`sync_all_profile_calendars_until`] did: each calendar it synced, and whether it reached the end of the list.
pub struct CalendarSyncRun {
    pub results: Vec<(String, Result<CalendarSyncReport, String>)>,
    /// False when `stop` said so, or the database went, before every linked calendar was synced: the run is not a
    /// sync, and is not recorded as one.
    pub complete: bool,
}

/// Every linked calendar synced, as the queue worker does it (the only sync the app runs): it holds the database only
/// while one profile's calendar syncs, and checks `stop` before each calendar and before each request to Google within
/// one (or the database is gone). A worker that is being dropped lets go of the database after the Google call in flight: at most four requests
/// of 30 s each (a token refresh, the call, a refresh after a 401 and its retry).
pub fn sync_all_profile_calendars_until(
    db: std::sync::Weak<Mutex<Database>>,
    stop: &dyn Fn() -> bool,
    binding: &CalendarBinding,
) -> CalendarSyncRun {
    let stopped = |results| CalendarSyncRun {
        results,
        complete: false,
    };
    if !binding.holds() {
        // The session this tick was captured from is gone (a sign-out, another account's
        // sign-in): the tick drops rather than writing the next account's session.
        return stopped(Vec::new());
    }
    let Some(strong) = db.upgrade() else {
        return stopped(Vec::new());
    };
    let tins = match lock_timing::lock(&strong) {
        Ok(db) => db
            .list_profile_calendar_links()
            .unwrap_or_default()
            .into_iter()
            .map(|link| link.profile_tin)
            .collect::<Vec<_>>(),
        Err(_) => return stopped(Vec::new()),
    };

    drop(strong);
    let mut results = Vec::new();
    for tin in tins {
        if stop() {
            return stopped(results);
        }
        let Some(db) = db.upgrade() else {
            return stopped(results);
        };
        if !binding.holds() {
            return stopped(results);
        }
        match sync_profile_calendar_until(db, &tin, stop, binding) {
            Ok((report, stopped_inside)) => {
                results.push((tin, Ok(report)));
                if stopped_inside {
                    return stopped(results);
                }
            }
            Err(error) => results.push((
                tin,
                Err(crate::logging::redact_external_text_for_log(
                    &error.to_string(),
                )),
            )),
        }
    }
    CalendarSyncRun {
        results,
        complete: true,
    }
}

/// One profile's calendar synced, checking `stop` before each request to Google. Answers the report and whether
/// `stop` cut it short; a sync cut short records no result for the calendar (its last one stays), and what it did not reach
/// waits for the next sync.
fn sync_profile_calendar_until(
    db: Arc<Mutex<Database>>,
    tin: &str,
    stop: &dyn Fn() -> bool,
    binding: &CalendarBinding,
) -> Result<(CalendarSyncReport, bool), anyhow::Error> {
    let (link, desired, existing, excluded_undated) = {
        let db_guard =
            lock_timing::lock(&db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
        let link = db_guard
            .get_profile_calendar_link(tin)?
            .ok_or_else(|| anyhow::anyhow!("No linked Google Calendar"))?;
        let profile = db_guard
            .get_profile(tin)?
            .ok_or_else(|| anyhow::anyhow!("Profile not found"))?;
        let (desired, excluded) = desired_events_for_sync(&db_guard, &profile)?;
        let existing = db_guard.list_calendar_event_links(tin)?;
        (link, desired, existing, excluded)
    };

    let client = match &binding.owner {
        Some(owner) => GoogleCalendarClient::for_owner(owner),
        None => Err(anyhow::anyhow!(
            "Google Calendar needs a signed-in account: the connection is kept per account"
        )),
    };
    let result = client
        .map_err(external_calendar_error)
        .and_then(|mut client| {
            sync_snapshot(
                &db,
                &link,
                desired,
                existing,
                excluded_undated,
                &mut client,
                stop,
            )
        });
    if !matches!(result, Ok((_, true)))
        && let Ok(db_guard) = lock_timing::lock(&db)
    {
        let error = result
            .as_ref()
            .err()
            .map(|error| crate::logging::redact_external_text_for_log(&error.to_string()));
        let _ = db_guard.set_profile_calendar_sync_result(tin, error.as_deref());
    }
    result
}

/// The event calls a sync makes: Google's Calendar API, or a test's fake.
trait CalendarEvents {
    fn create_event(&mut self, calendar_id: &str, body: &Value) -> Result<String, anyhow::Error>;
    fn update_event(
        &mut self,
        calendar_id: &str,
        event_id: &str,
        body: &Value,
    ) -> Result<(), anyhow::Error>;
    fn delete_event(&mut self, calendar_id: &str, event_id: &str) -> Result<(), anyhow::Error>;
}

impl CalendarEvents for GoogleCalendarClient {
    fn create_event(&mut self, calendar_id: &str, body: &Value) -> Result<String, anyhow::Error> {
        GoogleCalendarClient::create_event(self, calendar_id, body)
    }

    fn update_event(
        &mut self,
        calendar_id: &str,
        event_id: &str,
        body: &Value,
    ) -> Result<(), anyhow::Error> {
        GoogleCalendarClient::update_event(self, calendar_id, event_id, body)
    }

    fn delete_event(&mut self, calendar_id: &str, event_id: &str) -> Result<(), anyhow::Error> {
        GoogleCalendarClient::delete_event(self, calendar_id, event_id)
    }
}

fn desired_events_for_sync(
    db: &Database,
    profile: &TaxpayerProfile,
) -> Result<(Vec<DesiredCalendarEvent>, usize), anyhow::Error> {
    if profile.is_archived {
        Ok((Vec::new(), 0))
    } else {
        build_desired_events(db, profile)
    }
}

/// Google/rollback detail is external or operating-system text before it is stored
/// as a sync result or logged by the worker.
fn external_calendar_error(error: anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!(
        "{}",
        crate::logging::redact_external_text_for_log(&format!("{error:#}"))
    )
}

/// One calendar's events made to match `desired`. `stop` is checked before each call to `client`: once it says so, the
/// sync answers what it did so far and `true`.
fn sync_snapshot(
    db: &Arc<Mutex<Database>>,
    link: &ProfileCalendarLink,
    desired: Vec<DesiredCalendarEvent>,
    existing: Vec<CalendarEventLink>,
    excluded_undated: usize,
    client: &mut dyn CalendarEvents,
    stop: &dyn Fn() -> bool,
) -> Result<(CalendarSyncReport, bool), anyhow::Error> {
    let desired_by_key: BTreeMap<_, _> = desired
        .into_iter()
        .map(|event| (event.obligation_key.clone(), event))
        .collect();
    let existing_by_key: BTreeMap<_, _> = existing
        .into_iter()
        .map(|event| (event.obligation_key.clone(), event))
        .collect();
    let mut report = CalendarSyncReport {
        inserted: 0,
        updated: 0,
        deleted: 0,
        unchanged: 0,
        excluded_undated,
    };

    for (key, event) in &desired_by_key {
        if let Some(stored) = existing_by_key.get(key) {
            if stored.content_hash == event.content_hash {
                report.unchanged += 1;
                continue;
            }
            if stop() {
                return Ok((report, true));
            }
            match client.update_event(
                &link.google_calendar_id,
                &stored.google_event_id,
                &event.body,
            ) {
                Ok(()) => {
                    save_event_mapping(db, &link.profile_tin, event, &stored.google_event_id)?;
                    report.updated += 1;
                }
                Err(error) if is_resource_not_found(&error) => {
                    if stop() {
                        return Ok((report, true));
                    }
                    let google_event_id = client
                        .create_event(&link.google_calendar_id, &event.body)
                        .map_err(external_calendar_error)?;
                    save_event_mapping(db, &link.profile_tin, event, &google_event_id)?;
                    report.updated += 1;
                }
                Err(error) => return Err(external_calendar_error(error)),
            }
        } else {
            if stop() {
                return Ok((report, true));
            }
            let google_event_id = client
                .create_event(&link.google_calendar_id, &event.body)
                .map_err(external_calendar_error)?;
            save_event_mapping(db, &link.profile_tin, event, &google_event_id)?;
            report.inserted += 1;
        }
    }

    for (key, stored) in &existing_by_key {
        if desired_by_key.contains_key(key) {
            continue;
        }
        if stop() {
            return Ok((report, true));
        }
        if let Err(error) = client.delete_event(&link.google_calendar_id, &stored.google_event_id)
            && !is_resource_not_found(&error)
        {
            return Err(external_calendar_error(error));
        }
        let db = lock_timing::lock(db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
        db.delete_calendar_event_link(&link.profile_tin, key)?;
        report.deleted += 1;
    }

    Ok((report, false))
}

fn save_event_mapping(
    db: &Arc<Mutex<Database>>,
    tin: &str,
    event: &DesiredCalendarEvent,
    google_event_id: &str,
) -> Result<(), anyhow::Error> {
    let db = lock_timing::lock(db).map_err(|_| anyhow::anyhow!("Database lock poisoned"))?;
    db.save_calendar_event_link(&CalendarEventLink {
        profile_tin: tin.to_string(),
        obligation_key: event.obligation_key.clone(),
        google_event_id: google_event_id.to_string(),
        content_hash: event.content_hash.clone(),
        taxable_year: event.taxable_year,
        form_code: event.form_code.clone(),
        period_label: event.period_label.clone(),
    })?;
    Ok(())
}

pub fn build_desired_events(
    db: &Database,
    profile: &TaxpayerProfile,
) -> Result<(Vec<DesiredCalendarEvent>, usize), anyhow::Error> {
    let mut desired = Vec::new();
    let mut excluded_undated = 0;
    let tin = profile.tin.full();
    let years = db.list_forms_set_years(&tin)?;
    let global_overrides = db.get_deadline_overrides();
    let selection = calendar_form_selection(db, &tin);

    for year in years {
        // The user's calendar form selection decides which Forms Set entries
        // become events; deselected forms also stay out of the undated count.
        let form_codes = db
            .active_form_codes_for_year(&tin, year)?
            .into_iter()
            .filter(|code| selection.allows(code))
            .collect::<Vec<_>>();
        let overrides =
            crate::forms::event_trigger::periodic_overrides(&global_overrides, profile, Some(year));
        let summaries = db.list_draft_summaries(&tin, year).unwrap_or_default();
        // The same filter the dashboard feed applies: a period that ended
        // before the business began is not owed and gets no event, using
        // the earliest start known for the branch. A form whose periods
        // are all pre-start is not owed, not undated, so the undated count
        // below reads the unfiltered list.
        let facts_start = db
            .effective_year_facts(&tin, year)
            .ok()
            .and_then(|facts| facts.facts.business_start_date);
        let start = profile.earliest_business_start(facts_start);
        let all_deadlines =
            DeadlineResolver::deadlines_for_forms(&form_codes, year as i32, &overrides);
        let dated_codes = all_deadlines
            .iter()
            .map(|deadline| deadline.form_code.clone())
            .collect::<BTreeSet<_>>();
        let deadlines =
            DeadlineResolver::filter_deadlines_for_listing(all_deadlines, start, &summaries);
        excluded_undated += form_codes
            .iter()
            .filter(|code| !dated_codes.contains(code.as_str()))
            .count();

        for deadline in deadlines {
            if !crate::integration::deadline_applies_to_profile(profile, &deadline) {
                continue;
            }
            let DeadlineKind::Dated {
                original_deadline,
                final_deadline,
            } = deadline.deadline
            else {
                excluded_undated += 1;
                continue;
            };
            let paid = deadline_is_paid(&deadline.period, &deadline.form_code, &summaries);
            let period_key = period_key(&deadline.period);
            let obligation_key = format!("{}:{}:{}", year, deadline.form_code, period_key);
            let period_label = concise_period_label(&deadline.period);
            desired.push(desired_event(
                profile,
                &deadline,
                (original_deadline, final_deadline),
                paid,
                EventNames {
                    obligation_key,
                    taxable_year: year,
                    period_label,
                    period_line: deadline.period.label(),
                },
            )?);
        }
    }

    // Decision D8c: each saved as-needed return that holds its entered
    // trigger date is a dated event too, keyed by the return, so the user
    // keeps one event per return (`event_trigger::dated_event_returns`, the
    // rows Home and the Calendar list).
    let overrides = crate::forms::event_trigger::as_needed_overrides(&global_overrides, profile);
    let working = crate::official_holidays::business_day_calendar();
    for dated in crate::forms::event_trigger::dated_event_returns(db, &tin, &overrides, &working)? {
        if !selection.allows(&dated.summary.form_code) {
            continue;
        }
        let DeadlineKind::Dated {
            original_deadline,
            final_deadline,
        } = dated.deadline.deadline
        else {
            continue;
        };
        let trigger = format!(
            "{} {}",
            dated.trigger.rule.trigger,
            dated.trigger.date.format("%Y-%m-%d")
        );
        desired.push(desired_event(
            profile,
            &dated.deadline,
            (original_deadline, final_deadline),
            dated.summary.status == FilingStatus::Paid,
            EventNames {
                obligation_key: format!(
                    "{}:{}:return-{}",
                    dated.summary.taxable_year, dated.summary.form_code, dated.summary.id
                ),
                taxable_year: dated.summary.taxable_year,
                period_line: format!("As needed: {trigger}"),
                period_label: trigger,
            },
        )?);
    }
    desired.sort_by(|a, b| a.obligation_key.cmp(&b.obligation_key));
    Ok((desired, excluded_undated))
}

/// How one event is named: its stable key, year and the period's words.
struct EventNames {
    obligation_key: String,
    taxable_year: u16,
    /// Short, for the title ("2026-10", "Removal 2026-10-07").
    period_label: String,
    /// Long, for the description.
    period_line: String,
}

fn desired_event(
    profile: &TaxpayerProfile,
    deadline: &crate::calendar_rules::ResolvedTaxDeadline,
    (original_deadline, final_deadline): (chrono::NaiveDate, chrono::NaiveDate),
    paid: bool,
    names: EventNames,
) -> Result<DesiredCalendarEvent, anyhow::Error> {
    let tin = profile.tin.full();
    let EventNames {
        obligation_key,
        taxable_year,
        period_label,
        period_line,
    } = names;
    let title_prefix = if paid { "[Filed] " } else { "" };
    let masked_tin = mask_tin(&tin);
    let mut description = format!(
        "Tax profile: {} ({})\nForm: {} - {}\n{}\nFinal deadline: {}\nStatus: {}",
        profile.full_name,
        masked_tin,
        deadline.display_form_no,
        deadline.form_name,
        period_line,
        final_deadline,
        deadline.status.label(),
    );
    if original_deadline != final_deadline {
        description.push_str(&format!("\nOriginal deadline: {original_deadline}"));
    }
    if let Some(source) = &deadline.source_reference {
        description.push_str(&format!("\nSource: {source}"));
    }
    if !deadline.description.is_empty() {
        description.push_str(&format!("\n\n{}", deadline.description));
    }

    let reminders = if paid {
        json!({"useDefault": false, "overrides": []})
    } else {
        json!({
            "useDefault": false,
            "overrides": [
                {"method": "email", "minutes": 10080},
                {"method": "email", "minutes": 1440}
            ]
        })
    };
    let body = json!({
        "summary": format!("{title_prefix}[BIR] {} - {}", deadline.display_form_no, period_label),
        "description": description,
        "start": {"date": final_deadline.format("%Y-%m-%d").to_string()},
        "end": {"date": (final_deadline + Duration::days(1)).format("%Y-%m-%d").to_string()},
        "transparency": "transparent",
        "reminders": reminders,
        "extendedProperties": {
            "private": {
                "ebirformsManaged": "true",
                "profileKey": profile_key(&tin),
                "obligationKey": obligation_key
            }
        }
    });
    let content_hash = hex::encode(Sha256::digest(serde_json::to_vec(&body)?));
    Ok(DesiredCalendarEvent {
        obligation_key,
        taxable_year,
        form_code: deadline.form_code.clone(),
        period_label,
        content_hash,
        body,
    })
}

fn deadline_is_paid(
    period: &DeadlinePeriod,
    form_code: &str,
    summaries: &[FormDraftSummary],
) -> bool {
    summaries.iter().any(|summary| {
        summary.form_code == form_code
            && summary.status == FilingStatus::Paid
            && match period {
                DeadlinePeriod::Monthly { month, .. } => summary.month == Some(*month),
                DeadlinePeriod::Quarterly { quarter, .. } => summary.quarter == Some(*quarter),
                DeadlinePeriod::Annual { .. } => true,
                DeadlinePeriod::EventBased => false,
            }
    })
}

fn period_key(period: &DeadlinePeriod) -> String {
    match period {
        DeadlinePeriod::Monthly { month, .. } => format!("m{month:02}"),
        DeadlinePeriod::Quarterly { quarter, .. } => format!("q{quarter}"),
        DeadlinePeriod::Annual { .. } => "annual".to_string(),
        DeadlinePeriod::EventBased => "event".to_string(),
    }
}

fn concise_period_label(period: &DeadlinePeriod) -> String {
    match period {
        DeadlinePeriod::Monthly {
            taxable_year,
            month,
        } => format!("{taxable_year}-{month:02}"),
        DeadlinePeriod::Quarterly {
            taxable_year,
            quarter,
        } => format!("{taxable_year} Q{quarter}"),
        DeadlinePeriod::Annual { taxable_year } => format!("{taxable_year} Annual"),
        DeadlinePeriod::EventBased => "Event-based".to_string(),
    }
}

fn mask_tin(tin: &str) -> String {
    let suffix = tin
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>();
    format!("TIN ending {suffix}")
}

/// A profile's stable, non-identifying key: the SHA-256 of its TIN. Used to
/// scope Google's extendedProperties and the iCalendar UID without writing a
/// raw TIN into data that leaves the app.
pub(crate) fn profile_key(tin: &str) -> String {
    hex::encode(Sha256::digest(tin.as_bytes()))
}

struct GoogleCalendarClient {
    http: reqwest::blocking::Client,
    credentials: GoogleCalendarCredential,
    /// The keychain account this client's credentials belong to. A token refresh writes back
    /// to exactly this entry — the account the client was built for, never whoever is signed
    /// in when the refresh lands.
    account: String,
}

impl GoogleCalendarClient {
    fn new() -> Result<Self, anyhow::Error> {
        Self::for_account(keychain_account()?)
    }

    /// The client of one owner's connection: a sync tick's captured owner, so a sign-in
    /// mid-tick never retargets its Google calls at the next account's token.
    fn for_owner(owner: &crate::account_session::OwnerKey) -> Result<Self, anyhow::Error> {
        Self::for_account(keychain_account_for(owner))
    }

    fn for_account(account: String) -> Result<Self, anyhow::Error> {
        Ok(Self {
            http: crate::http_timeouts::bounded_blocking_client(),
            credentials: load_credentials_under(&account)?,
            account,
        })
    }

    fn create_calendar(&mut self, name: &str) -> Result<String, anyhow::Error> {
        let body = json!({
            "summary": name,
            "description": "BIR filing deadlines managed by Buwiz Forms.",
            "timeZone": "Asia/Manila"
        });
        let response = self.send("POST", &format!("{CALENDAR_API}/calendars"), Some(&body))?;
        response
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| anyhow::anyhow!("Google did not return a calendar ID"))
    }

    fn delete_calendar(&mut self, calendar_id: &str) -> Result<(), anyhow::Error> {
        self.send_empty(
            "DELETE",
            &format!(
                "{CALENDAR_API}/calendars/{}",
                urlencoding::encode(calendar_id)
            ),
        )
    }

    fn create_event(&mut self, calendar_id: &str, body: &Value) -> Result<String, anyhow::Error> {
        let response = self.send(
            "POST",
            &format!(
                "{CALENDAR_API}/calendars/{}/events",
                urlencoding::encode(calendar_id)
            ),
            Some(body),
        )?;
        response
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| anyhow::anyhow!("Google did not return an event ID"))
    }

    fn update_event(
        &mut self,
        calendar_id: &str,
        event_id: &str,
        body: &Value,
    ) -> Result<(), anyhow::Error> {
        self.send(
            "PUT",
            &format!(
                "{CALENDAR_API}/calendars/{}/events/{}",
                urlencoding::encode(calendar_id),
                urlencoding::encode(event_id)
            ),
            Some(body),
        )?;
        Ok(())
    }

    fn delete_event(&mut self, calendar_id: &str, event_id: &str) -> Result<(), anyhow::Error> {
        self.send_empty(
            "DELETE",
            &format!(
                "{CALENDAR_API}/calendars/{}/events/{}",
                urlencoding::encode(calendar_id),
                urlencoding::encode(event_id)
            ),
        )
    }

    fn send(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&Value>,
    ) -> Result<Value, anyhow::Error> {
        let text = self.send_text(method, url, body)?;
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_str(&text)?)
        }
    }

    fn send_empty(&mut self, method: &str, url: &str) -> Result<(), anyhow::Error> {
        self.send_text(method, url, None)?;
        Ok(())
    }

    fn send_text(
        &mut self,
        method: &str,
        url: &str,
        body: Option<&Value>,
    ) -> Result<String, anyhow::Error> {
        if self.credentials.expires_at_unix <= Utc::now().timestamp() + 60 {
            self.refresh()?;
        }
        let mut retried = false;
        loop {
            let method = reqwest::Method::from_bytes(method.as_bytes())?;
            let mut request = self
                .http
                .request(method, url)
                .bearer_auth(&self.credentials.access_token);
            if let Some(body) = body {
                request = request
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(serde_json::to_vec(body)?);
            }
            let response = request.send()?;
            if response.status() == reqwest::StatusCode::UNAUTHORIZED && !retried {
                self.refresh()?;
                retried = true;
                continue;
            }
            let status = response.status();
            let text = response.text()?;
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(CalendarResourceNotFound.into());
            }
            if !status.is_success() {
                return Err(anyhow::anyhow!(
                    "{}",
                    crate::email::google_error::failed_request(
                        "Google Calendar API error",
                        status,
                        &text
                    )
                ));
            }
            return Ok(text);
        }
    }

    fn refresh(&mut self) -> Result<(), anyhow::Error> {
        let client_id = google_client_id()?;
        let response = self
            .http
            .post(TOKEN_URL)
            .form(&with_client_secret(vec![
                ("client_id", client_id),
                ("grant_type", "refresh_token".into()),
                ("refresh_token", self.credentials.refresh_token.clone()),
            ]))
            .send()?;
        let status = response.status();
        let text = response.text()?;
        if !status.is_success() {
            return Err(anyhow::anyhow!(
                "{}",
                crate::email::google_error::failed_request(
                    "Google token refresh failed",
                    status,
                    &text
                )
            ));
        }
        let body: Value = serde_json::from_str(&text)?;
        self.credentials.access_token = body
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("Token refresh omitted access_token"))?
            .to_string();
        self.credentials.expires_at_unix = Utc::now().timestamp()
            + body
                .get("expires_in")
                .and_then(Value::as_i64)
                .unwrap_or(3600);
        save_credentials_under(&self.account, &self.credentials)?;
        Ok(())
    }
}

fn start_calendar_oauth_flow() -> Result<GoogleCalendarCredential, anyhow::Error> {
    let client_id = google_client_id()?;
    start_calendar_oauth_flow_with_opener(client_id, crate::cloud_account::open_browser)
}

/// The Calendar sign-in flow with its browser opener chosen by the caller (tests answer failure without opening one).
fn start_calendar_oauth_flow_with_opener(
    client_id: String,
    open_browser: impl FnOnce(&str) -> Result<(), String>,
) -> Result<GoogleCalendarCredential, anyhow::Error> {
    use crate::email::oauth_server;
    use data_encoding::BASE64URL_NOPAD;
    use rand::RngExt;

    let mut rng = rand::rng();
    let bytes: Vec<u8> = (0..32).map(|_| rng.random::<u8>()).collect();
    let verifier = BASE64URL_NOPAD.encode(&bytes);
    let challenge = BASE64URL_NOPAD.encode(&Sha256::digest(verifier.as_bytes()));
    let state_bytes: Vec<u8> = (0..32).map(|_| rng.random::<u8>()).collect();
    let state = BASE64URL_NOPAD.encode(&state_bytes);
    let (port, pending) = oauth_server::bind_callback_server(state.clone())?;
    let redirect_uri = format!("http://127.0.0.1:{port}");
    let auth_url = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        urlencoding::encode(&client_id),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode(CALENDAR_SCOPE),
        urlencoding::encode(&challenge),
        urlencoding::encode(&state),
    );
    open_browser(&auth_url).map_err(|e| crate::email::google_error::browser_not_opened(&e))?;
    let rx = pending.start();
    let code = rx
        .recv()
        .map_err(|_| anyhow::anyhow!("OAuth callback was cancelled"))?
        .map_err(anyhow::Error::msg)?;
    let http = reqwest::blocking::Client::new();
    let response = http
        .post(TOKEN_URL)
        .form(&with_client_secret(vec![
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code".into()),
            ("code_verifier", verifier),
        ]))
        .send()?;
    let status = response.status();
    let text = response.text()?;
    if !status.is_success() {
        return Err(anyhow::anyhow!(
            "{}",
            crate::email::google_error::failed_request("Google OAuth failed", status, &text)
        ));
    }
    let tokens: Value = serde_json::from_str(&text)?;
    let access_token = tokens
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("Google OAuth omitted access_token"))?
        .to_string();
    let refresh_token = tokens
        .get("refresh_token")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("Google OAuth omitted refresh_token"))?
        .to_string();
    let userinfo_text = http
        .get(USERINFO_URL)
        .bearer_auth(&access_token)
        .send()?
        .error_for_status()?
        .text()?;
    let userinfo: Value = serde_json::from_str(&userinfo_text)?;
    let email = userinfo
        .get("email")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("Google userinfo omitted email"))?
        .to_string();
    Ok(GoogleCalendarCredential {
        email,
        access_token,
        refresh_token,
        expires_at_unix: Utc::now().timestamp()
            + tokens
                .get("expires_in")
                .and_then(Value::as_i64)
                .unwrap_or(3600),
    })
}

fn google_client_id() -> Result<String, anyhow::Error> {
    crate::test_env::var("GOOGLE_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("GOOGLE_CLIENT_ID").map(String::from))
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("GOOGLE_CLIENT_ID is not configured"))
}

/// A Desktop client's secret, if one is configured. Google treats it as not confidential and native clients have
/// none, so the client id alone configures Google; the secret is sent only when present.
fn google_client_secret() -> Option<String> {
    crate::test_env::var("GOOGLE_CLIENT_SECRET")
        .ok()
        .or_else(|| option_env!("GOOGLE_CLIENT_SECRET").map(String::from))
        .filter(|value| !value.trim().is_empty())
}

/// A token request's form, with `client_secret` added only when one is configured.
fn with_client_secret(mut form: Vec<(&'static str, String)>) -> Vec<(&'static str, String)> {
    if let Some(secret) = google_client_secret() {
        form.push(("client_secret", secret));
    }
    form
}

fn google_oauth_is_configured() -> bool {
    google_client_id().is_ok()
}

fn is_resource_not_found(error: &anyhow::Error) -> bool {
    error.downcast_ref::<CalendarResourceNotFound>().is_some()
}

fn rollback_result_label<T>(result: &Result<T, anyhow::Error>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => error.to_string(),
    }
}

// `BUWIZ_NO_KEYCHAIN=1`: the three functions below never reach the OS
// keychain. Nothing is stored (not connected), a save is refused, and there is
// nothing to delete.

fn save_credentials(credentials: &GoogleCalendarCredential) -> Result<(), anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Err(anyhow::anyhow!(
            "Google Calendar credentials cannot be saved: the OS keychain is switched off ({}=1)",
            crate::platform::NO_KEYCHAIN_ENV
        ));
    }
    save_credentials_under(&keychain_account()?, credentials)
}

fn save_credentials_under(
    account: &str,
    credentials: &GoogleCalendarCredential,
) -> Result<(), anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Err(anyhow::anyhow!(
            "Google Calendar credentials cannot be saved: the OS keychain is switched off ({}=1)",
            crate::platform::NO_KEYCHAIN_ENV
        ));
    }
    let serialized = serde_json::to_string(credentials)?;
    keychain_set(account, &serialized)
}

fn load_credentials() -> Result<GoogleCalendarCredential, anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Err(anyhow::anyhow!("Google Calendar account is not connected"));
    }
    load_credentials_under(&keychain_account()?)
}

fn load_credentials_under(account: &str) -> Result<GoogleCalendarCredential, anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Err(anyhow::anyhow!("Google Calendar account is not connected"));
    }
    Ok(serde_json::from_str(&keychain_get(account)?)?)
}

fn delete_credentials() -> Result<(), anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Ok(());
    }
    delete_credentials_under(&keychain_account()?)
}

fn delete_credentials_under(account: &str) -> Result<(), anyhow::Error> {
    if crate::platform::keychain_disabled() {
        return Ok(());
    }
    keychain_delete(account)
}

// macOS: Security.framework first, the `security` CLI as a fallback for
// items earlier releases created with it (see `crate::keychain`).

#[cfg(target_os = "macos")]
fn keychain_set(account: &str, value: &str) -> Result<(), anyhow::Error> {
    use crate::keychain::{NativeKeychain, SecurityCli, upsert_with_fallback};
    upsert_with_fallback(
        &NativeKeychain,
        &SecurityCli,
        KEYCHAIN_SERVICE,
        account,
        value,
    )
    .map_err(|error| anyhow::anyhow!("Failed to save Google Calendar credentials: {error}"))
}

#[cfg(target_os = "macos")]
fn keychain_get(account: &str) -> Result<String, anyhow::Error> {
    use crate::keychain::{Lookup, NativeKeychain, SecurityCli, read_with_fallback};
    match read_with_fallback(&NativeKeychain, &SecurityCli, KEYCHAIN_SERVICE, account) {
        Lookup::Found(value) => Ok(value),
        Lookup::Missing => Err(anyhow::anyhow!("Google Calendar account is not connected")),
        Lookup::Unreadable(error) | Lookup::Unavailable(error) => Err(anyhow::anyhow!(
            "Could not read Google Calendar credentials from the keychain: {error}"
        )),
    }
}

#[cfg(target_os = "macos")]
fn keychain_delete(account: &str) -> Result<(), anyhow::Error> {
    use crate::keychain::{NativeKeychain, SecurityCli, delete_with_fallback};
    delete_with_fallback(&NativeKeychain, &SecurityCli, KEYCHAIN_SERVICE, account)
        .map_err(|error| anyhow::anyhow!("Failed to remove Google Calendar credentials: {error}"))
}

#[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
fn keychain_set(account: &str, value: &str) -> Result<(), anyhow::Error> {
    keyring::Entry::new(KEYCHAIN_SERVICE, account)?.set_password(value)?;
    Ok(())
}

#[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
fn keychain_get(account: &str) -> Result<String, anyhow::Error> {
    Ok(keyring::Entry::new(KEYCHAIN_SERVICE, account)?.get_password()?)
}

#[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
fn keychain_delete(account: &str) -> Result<(), anyhow::Error> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(target_os = "android")]
fn keychain_set(_account: &str, _value: &str) -> Result<(), anyhow::Error> {
    Err(anyhow::anyhow!(
        "The OS keychain is not available on Android"
    ))
}

#[cfg(target_os = "android")]
fn keychain_get(_account: &str) -> Result<String, anyhow::Error> {
    Err(anyhow::anyhow!("Google Calendar account is not connected"))
}

#[cfg(target_os = "android")]
fn keychain_delete(_account: &str) -> Result<(), anyhow::Error> {
    Ok(())
}

#[cfg(test)]
mod tests {
    /// #527: the keychain entry is scoped per account — two owners never share a connection,
    /// and with nobody signed in there is no entry at all.
    #[test]
    fn the_keychain_entry_is_per_account() {
        let owner_a = crate::account_session::OwnerKey {
            origin: "https://account.example".to_string(),
            user_id: "user-a".to_string(),
        };
        let owner_b = crate::account_session::OwnerKey {
            origin: "https://account.example".to_string(),
            user_id: "user-b".to_string(),
        };
        crate::account_session::cache_owner(Some(owner_a.clone()));
        let entry_a = keychain_account().expect("signed in: an entry");
        crate::account_session::cache_owner(Some(owner_b.clone()));
        let entry_b = keychain_account().expect("signed in: an entry");
        assert_ne!(
            entry_a, entry_b,
            "two accounts never share a keychain entry"
        );
        assert_eq!(entry_a, keychain_account_for(&owner_a));
        assert_eq!(entry_b, keychain_account_for(&owner_b));
        crate::account_session::cache_owner(None);
        assert!(
            keychain_account().is_err(),
            "with nobody signed in there is no calendar connection at all"
        );
    }

    /// #527: a sanitising map (`_` to `-`) would merge `u_1` and `u-1` into one entry — one
    /// account's Google token readable and overwritable under the other. The encoding never collides.
    #[test]
    fn user_ids_that_differ_only_in_punctuation_never_share_an_entry() {
        let owner_underscore = crate::account_session::OwnerKey {
            origin: "https://account.example".to_string(),
            user_id: "u_1".to_string(),
        };
        let owner_dash = crate::account_session::OwnerKey {
            origin: "https://account.example".to_string(),
            user_id: "u-1".to_string(),
        };
        assert_ne!(
            keychain_account_for(&owner_underscore),
            keychain_account_for(&owner_dash),
            "u_1 and u-1 are different accounts: one entry would share the token"
        );
    }

    fn owner(user_id: &str) -> crate::account_session::OwnerKey {
        crate::account_session::OwnerKey {
            origin: "https://account.example".to_string(),
            user_id: user_id.to_string(),
        }
    }

    /// #527: the connect waits on the browser for minutes. B signing in during the wait must
    /// not receive A's fresh Google token in B's keychain entry: the save is refused.
    #[test]
    fn a_connect_save_is_refused_when_the_account_changes_mid_wait() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let before = crate::session_epoch::current();
        crate::account_session::cache_owner(Some(owner("user-a")));
        let db = Arc::new(Mutex::new(
            Database::open(NamedTempFile::new().unwrap().path()).unwrap(),
        ));
        let result = connect_google_calendar_account_with(db, || {
            // Mid-wait: A's session ends and B signs in.
            crate::account_session::cache_owner(Some(owner("user-b")));
            crate::session_epoch::set(crate::session_epoch::current() + 1);
            Ok(GoogleCalendarCredential {
                email: "a@gmail.example".into(),
                access_token: "a-access".into(),
                refresh_token: "a-refresh".into(),
                expires_at_unix: 0,
            })
        });
        let error = result.expect_err("the save must be refused");
        assert!(
            error.to_string().contains("account changed"),
            "the refusal is plain: {error}"
        );
        crate::account_session::cache_owner(None);
        crate::session_epoch::set(before);
    }

    /// #527: a sync tick captured under A drops its writes when the session changes while it
    /// runs — the last-sync marker never lands, so nothing of the tick is recorded under B.
    #[test]
    fn a_sync_tick_drops_when_the_session_changes_mid_run() {
        let _epoch_turn = crate::session_epoch::test_turn();
        let before = crate::session_epoch::current();
        crate::account_session::cache_owner(Some(owner("user-a")));
        let binding = CalendarBinding::capture();
        // B signs in before the tick even reaches the first calendar.
        crate::account_session::cache_owner(Some(owner("user-b")));
        crate::session_epoch::set(crate::session_epoch::current() + 1);
        let file = NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).unwrap();
        let profile = test_profile();
        let tin = profile.tin.full();
        db.save_profile(profile).unwrap();
        db.save_profile_calendar_link(&linked(&tin)).unwrap();
        let db = Arc::new(Mutex::new(db));
        let run = sync_all_profile_calendars_until(Arc::downgrade(&db), &|| false, &binding);
        assert!(
            !run.complete,
            "a tick whose session ended is not a sync and is not recorded"
        );
        assert!(
            run.results.is_empty(),
            "no calendar was synced under the new account"
        );
        crate::account_session::cache_owner(None);
        crate::session_epoch::set(before);
    }

    use super::*;
    use crate::calendar_rules::DeadlinePeriod;
    use crate::forms::{FilingPeriod, FormSetSource, PerYearFormsSet};
    use crate::naming::Tin;
    use crate::profile::{TaxpayerProfile, TaxpayerType};
    use tempfile::NamedTempFile;

    fn callback_port(auth_url: &str) -> u16 {
        let marker = "redirect_uri=http%3A%2F%2F127.0.0.1%3A";
        let start = auth_url.find(marker).expect("callback address") + marker.len();
        auth_url[start..]
            .split('&')
            .next()
            .expect("port")
            .parse()
            .expect("numeric port")
    }

    #[test]
    fn a_browser_that_fails_to_open_ends_the_wait_at_once_and_frees_the_port() {
        use crate::email::google_error::{BROWSER_NOT_OPENED_MESSAGE, BrowserNotOpened};
        use std::net::TcpListener;
        use std::time::Instant;

        let mut port = None;
        let started = Instant::now();
        let error = start_calendar_oauth_flow_with_opener("test-client".into(), |url| {
            port = Some(callback_port(url));
            Err(format!("launcher failed for PRIVATE-LINK {url}"))
        })
        .expect_err("browser failure must fail the sign-in");

        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "the wait did not end at once: {:?}",
            started.elapsed()
        );
        assert_eq!(error.to_string(), BROWSER_NOT_OPENED_MESSAGE);
        assert!(error.downcast_ref::<BrowserNotOpened>().is_some());
        assert!(!error.to_string().contains("PRIVATE-LINK"));
        let port = port.expect("the opener saw the consent link");
        assert!(
            TcpListener::bind(("127.0.0.1", port)).is_ok(),
            "the listener's port is still held"
        );
    }

    #[test]
    fn default_selection_allows_every_form() {
        let selection = CalendarFormSelection::default();
        assert!(selection.allows("2551Q"));
        assert!(selection.allows("0605"));
        assert!(selection.allows("CUSTOM_FORM"));
    }

    #[test]
    fn recurring_preset_drops_event_driven_and_unknown_forms() {
        let selection = CalendarFormSelection {
            preset: CalendarFormPreset::RecurringOnly,
            ..Default::default()
        };
        assert!(selection.allows("2551Q"));
        assert!(selection.allows("1601C"));
        // 0605 is an event-driven payment form (OpenEnded frequency).
        assert!(!selection.allows("0605"));
        // Custom codes have no official frequency: fail closed.
        assert!(!selection.allows("CUSTOM_FORM"));
    }

    #[test]
    fn manual_overrides_beat_the_preset_and_exclude_beats_include() {
        let mut selection = CalendarFormSelection {
            preset: CalendarFormPreset::RecurringOnly,
            ..Default::default()
        };
        selection.toggle("0605"); // preset denies -> becomes manual include
        assert!(selection.allows("0605"));
        assert!(selection.is_overridden("0605"));

        selection.toggle("2551Q"); // preset allows -> becomes manual exclude
        assert!(!selection.allows("2551Q"));

        // Toggling back removes the override instead of stacking lists.
        selection.toggle("0605");
        assert!(!selection.allows("0605"));
        assert!(!selection.is_overridden("0605"));

        // Exclude wins if both lists ever contain the same code.
        let conflicted = CalendarFormSelection {
            preset: CalendarFormPreset::AllForms,
            manual_include: vec!["2550Q".to_string()],
            manual_exclude: vec!["2550Q".to_string()],
        };
        assert!(!conflicted.allows("2550Q"));
    }

    #[test]
    fn switching_presets_drops_redundant_overrides() {
        let mut selection = CalendarFormSelection {
            preset: CalendarFormPreset::RecurringOnly,
            manual_include: vec!["0605".to_string()],
            manual_exclude: vec!["2551Q".to_string()],
        };
        // Under AllForms the 0605 include is redundant; the 2551Q exclude
        // still differs from the preset and must survive.
        selection.set_preset(CalendarFormPreset::AllForms);
        assert!(selection.manual_include.is_empty());
        assert_eq!(selection.manual_exclude, vec!["2551Q".to_string()]);
        assert!(selection.allows("0605"));
        assert!(!selection.allows("2551Q"));
    }

    #[test]
    fn selection_round_trips_through_settings() {
        let file = NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).unwrap();
        let tin = "123456789000";

        // Absent -> default.
        assert_eq!(
            calendar_form_selection(&db, tin),
            CalendarFormSelection::default()
        );

        let mut selection = CalendarFormSelection {
            preset: CalendarFormPreset::RecurringOnly,
            ..Default::default()
        };
        selection.toggle("0605");
        save_calendar_form_selection(&db, tin, &selection).unwrap();
        assert_eq!(calendar_form_selection(&db, tin), selection);

        // Corrupt JSON falls back to default instead of erroring.
        db.set_setting(&format!("{FORM_SELECTION_SETTING_PREFIX}{tin}"), "not json")
            .unwrap();
        assert_eq!(
            calendar_form_selection(&db, tin),
            CalendarFormSelection::default()
        );
    }

    fn test_profile() -> TaxpayerProfile {
        let mut profile = TaxpayerProfile {
            confirmation_email: None,
            copy: None,
            id: None,
            full_name: "Calendar Test Corp".into(),
            tin: Tin {
                segment1: "123".into(),
                segment2: "456".into(),
                segment3: "789".into(),
                branch: "000".into(),
            },
            rdo_code: "039".into(),
            line_of_business: "Software".into(),
            registered_address: "Quezon City".into(),
            zip_code: "1100".into(),
            phone: "09170000000".into(),
            email: "calendar@example.com".into(),
            default_form_type: "0619E".into(),
            taxpayer_type: TaxpayerType::Corporation,
            is_vat_registered: false,
            business_start_date: None,
            birth_date: None,
            tax_classification: None,
            eopt_tier: None,
            is_bmbe: false,
            is_gpp_partner: false,
            is_create_msme: false,
            is_expanded_withholding_agent: true,
            atc_codes: Vec::new(),
            excise_tax_categories: Vec::new(),
            tax_elections: Vec::new(),
            is_archived: false,
            profile_pin_hash: None,
            totp_secret: None,
            email_tracking_enabled: false,
            email_auth_method: Default::default(),
            imap_email: None,
            imap_port: None,
            imap_host: None,
            test_notification_enabled: false,
            imap_app_password: None,
            imap_app_password_credential_id: None,
            imap_app_password_verified_key: None,
            imap_app_password_verified_at: None,
            oauth_access_token: None,
            oauth_refresh_token: None,
            has_employees: false,
            is_dormant: false,
            has_single_employer: false,
            withholds_compensation: false,
            withholds_expanded: true,
            withholds_final: false,
            is_top_withholding_agent: false,
            is_government_withholding_entity: false,
            registration_activity_status: Default::default(),
            profile_versions: Vec::new(),
            compliance_source_mode: Default::default(),
            per_year_forms: Default::default(),
        };
        profile.ensure_profile_version_ledger();
        profile.per_year_forms.insert(
            2026,
            PerYearFormsSet::from_codes(2026, ["0619E"], FormSetSource::Manual),
        );
        profile
    }

    fn test_database() -> (NamedTempFile, Database) {
        let file = NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).unwrap();
        let forms = PerYearFormsSet::from_codes(2026, ["0619E"], FormSetSource::Manual);
        db.save_per_year_forms("123456789000", 2026, &forms)
            .unwrap();
        (file, db)
    }

    #[test]
    fn period_keys_are_stable() {
        assert_eq!(
            period_key(&DeadlinePeriod::Monthly {
                taxable_year: 2026,
                month: 2
            }),
            "m02"
        );
        assert_eq!(
            period_key(&DeadlinePeriod::Quarterly {
                taxable_year: 2026,
                quarter: 3
            }),
            "q3"
        );
        assert_eq!(
            period_key(&DeadlinePeriod::Annual { taxable_year: 2026 }),
            "annual"
        );
    }

    #[test]
    fn profile_calendar_requires_build_configuration_and_connected_account() {
        let configured_and_connected = GoogleCalendarConnection {
            configured: true,
            connected_email: Some("calendar@example.com".into()),
        };
        assert!(configured_and_connected.profile_calendar_available());

        let not_built_with_oauth = GoogleCalendarConnection {
            configured: false,
            connected_email: Some("calendar@example.com".into()),
        };
        assert!(!not_built_with_oauth.profile_calendar_available());

        let not_connected = GoogleCalendarConnection {
            configured: true,
            connected_email: None,
        };
        assert!(!not_connected.profile_calendar_available());

        let blank_connection_marker = GoogleCalendarConnection {
            configured: true,
            connected_email: Some("   ".into()),
        };
        assert!(!blank_connection_marker.profile_calendar_available());
    }

    #[test]
    fn mask_tin_only_exposes_suffix() {
        assert_eq!(mask_tin("123456789000"), "TIN ending 9000");
        assert!(!mask_tin("123456789000").contains("12345678"));
    }

    #[test]
    fn build_desired_events_uses_authoritative_forms_set() {
        let (_file, db) = test_database();

        let (events, excluded) = build_desired_events(&db, &test_profile()).unwrap();

        // The first two months of each quarter.
        assert_eq!(events.len(), 8);
        assert_eq!(excluded, 0);
        assert!(events.iter().all(|event| event.form_code == "0619E"));
    }

    /// Review F5: a saved as-needed return that holds its entered trigger
    /// date syncs as its own dated event, as the rows on Home and the
    /// Calendar; one that holds only a pre-filled date does not.
    #[test]
    fn a_dated_as_needed_return_syncs_as_its_own_event() {
        let (_file, db) = test_database();
        let gift = db
            .save_form_draft_v2(
                "123456789000",
                "1800",
                2026,
                &FilingPeriod::OpenEnded(1),
                &FilingStatus::Draft,
                &json!({"status": "Draft", "donation_month": 9, "donation_day": 15, "donation_year": 2026}),
            )
            .unwrap();
        db.save_form_draft_v2(
            "123456789000",
            "2200A",
            2026,
            &FilingPeriod::Monthly(9),
            &FilingStatus::Draft,
            &json!({"status": "Draft", "month": 9, "day": 14, "year": 2026}),
        )
        .unwrap();

        let (events, excluded) = build_desired_events(&db, &test_profile()).unwrap();
        assert_eq!(excluded, 0);
        let periodic = events
            .iter()
            .filter(|event| event.form_code == "0619E")
            .count();
        assert_eq!(periodic, 8, "the periodic events are unchanged");
        let dated: Vec<_> = events
            .iter()
            .filter(|event| event.form_code != "0619E")
            .collect();
        assert_eq!(dated.len(), 1, "the untouched 2200A has no event");
        let event = dated[0];
        assert_eq!(event.form_code, "1800");
        assert_eq!(event.obligation_key, format!("2026:1800:return-{gift}"));
        assert_eq!(
            event.body["start"]["date"], "2026-10-15",
            "30 days after the gift"
        );
        assert_eq!(event.body["summary"], "[BIR] 1800 - Donation 2026-09-15");
    }

    /// Decision P5-10: a damaged stored override is skipped, the good ones
    /// still move the synced events.
    #[test]
    fn the_sync_sees_the_good_overrides_beside_a_damaged_one() {
        let (_file, db) = test_database();
        db.set_setting(
            "deadline_overrides",
            r#"[{"id":"broken"},{"id":"a","title":"Good","source_reference":"RMC","affected_form_codes":["0619E"],"original_deadline":"2026-09-10","adjusted_deadline":"2026-09-22","affected_regions":[],"affected_taxpayer_types":[],"effective_from":null,"effective_until":null,"expires_at":null}]"#,
        )
        .unwrap();
        let (events, _) = build_desired_events(&db, &test_profile()).unwrap();
        let august = events
            .iter()
            .find(|event| event.obligation_key == "2026:0619E:m08")
            .unwrap();
        assert_eq!(august.body["start"]["date"], "2026-09-22");
    }

    #[test]
    fn paid_filing_disables_reminders_and_marks_event_filed() {
        let (_file, db) = test_database();
        db.save_form_draft_v2(
            "123456789000",
            "0619E",
            2026,
            &FilingPeriod::Monthly(1),
            &FilingStatus::Paid,
            &json!({"status": "paid"}),
        )
        .unwrap();

        let (events, _) = build_desired_events(&db, &test_profile()).unwrap();
        let january = events
            .iter()
            .find(|event| event.obligation_key.ends_with(":m01"))
            .unwrap();

        assert!(
            january.body["summary"]
                .as_str()
                .is_some_and(|summary| summary.starts_with("[Filed]"))
        );
        assert_eq!(
            january.body["reminders"]["overrides"],
            Value::Array(Vec::new())
        );
    }

    #[test]
    fn archived_profile_has_no_desired_events() {
        let (_file, db) = test_database();
        let mut profile = test_profile();
        profile.is_archived = true;

        let (events, excluded) = desired_events_for_sync(&db, &profile).unwrap();

        assert!(events.is_empty());
        assert_eq!(excluded, 0);
    }

    #[test]
    fn resource_not_found_error_is_recognized_through_anyhow() {
        let error = anyhow::Error::new(CalendarResourceNotFound);

        assert!(is_resource_not_found(&error));
    }

    #[test]
    fn with_the_keychain_off_the_calendar_is_not_connected_and_nothing_is_stored() {
        crate::test_env::with_var_scoped("BUWIZ_NO_KEYCHAIN", Some("1"), || {
            let credentials = GoogleCalendarCredential {
                email: "filer@example.test".into(),
                access_token: "access".into(),
                refresh_token: "refresh".into(),
                expires_at_unix: 0,
            };

            let load = load_credentials().expect_err("nothing is stored");
            assert!(load.to_string().contains("not connected"), "{load}");
            assert!(google_calendar_configuration().connected_email.is_none());
            let save = save_credentials(&credentials).expect_err("a save is refused");
            assert!(save.to_string().contains("switched off"), "{save}");
            delete_credentials().expect("nothing to delete is not an error");
            // Still nothing after the refused save.
            assert!(load_credentials().is_err());
        });
    }

    /// A sync that `stop` ends before every linked calendar is done says so, so the worker does not record it as a
    /// sync (the last sync time and a pending "sync now" stay as they were); one with nothing to stop it is complete.
    #[test]
    fn a_stopped_calendar_sync_is_not_complete() {
        let file = NamedTempFile::new().unwrap();
        let db = Database::open(file.path()).unwrap();
        db.save_profile(test_profile()).unwrap();
        db.save_profile_calendar_link(&ProfileCalendarLink {
            profile_tin: "123456789000".into(),
            google_calendar_id: "calendar-1".into(),
            calendar_name: "Deadlines".into(),
            enabled: true,
            last_synced_at: None,
            last_error: None,
        })
        .unwrap();
        let db = Arc::new(Mutex::new(db));

        let stopped = sync_all_profile_calendars_until(
            Arc::downgrade(&db),
            &|| true,
            &CalendarBinding::capture(),
        );
        assert!(!stopped.complete, "stopped before the linked calendar");
        assert!(stopped.results.is_empty());

        let empty = Arc::new(Mutex::new(
            Database::open(NamedTempFile::new().unwrap().path()).unwrap(),
        ));
        let none_linked = sync_all_profile_calendars_until(
            Arc::downgrade(&empty),
            &|| true,
            &CalendarBinding::capture(),
        );
        assert!(
            none_linked.complete,
            "no linked calendar: nothing left undone"
        );

        let gone = Arc::downgrade(&db);
        drop(db);
        assert!(
            !sync_all_profile_calendars_until(gone, &|| false, &CalendarBinding::capture())
                .complete,
            "the database went"
        );
    }

    fn linked(tin: &str) -> ProfileCalendarLink {
        ProfileCalendarLink {
            profile_tin: tin.into(),
            google_calendar_id: format!("calendar-{tin}"),
            calendar_name: "Deadlines".into(),
            enabled: true,
            last_synced_at: None,
            last_error: None,
        }
    }

    /// A stop that comes between two linked calendars: the first was synced (here it fails at once: with the keychain
    /// off nothing is connected, and no request leaves), the second is not touched, and the run is not complete.
    #[test]
    fn a_stop_between_calendars_leaves_the_next_one_untouched() {
        crate::test_env::with_var_scoped("BUWIZ_NO_KEYCHAIN", Some("1"), || {
            let file = NamedTempFile::new().unwrap();
            let db = Database::open(file.path()).unwrap();
            let first = test_profile();
            let mut second = test_profile();
            second.tin.segment3 = "790".into();
            second.full_name = "Second Calendar Corp".into();
            for profile in [first, second] {
                let tin = profile.tin.full();
                db.save_profile(profile).unwrap();
                db.save_profile_calendar_link(&linked(&tin)).unwrap();
            }
            let db = Arc::new(Mutex::new(db));

            let asked = std::cell::Cell::new(0);
            let stop = || {
                asked.set(asked.get() + 1);
                asked.get() > 1
            };
            let run = sync_all_profile_calendars_until(
                Arc::downgrade(&db),
                &stop,
                &CalendarBinding::capture(),
            );

            assert!(!run.complete, "stopped before the second calendar");
            assert_eq!(run.results.len(), 1, "only the first calendar was synced");
            let (synced, result) = &run.results[0];
            assert!(result.is_err(), "nothing connected: {result:?}");
            let db = db.lock().unwrap();
            for link in db.list_profile_calendar_links().unwrap() {
                if &link.profile_tin == synced {
                    assert!(
                        link.last_error.is_some(),
                        "the first calendar's result is recorded"
                    );
                } else {
                    assert!(
                        link.last_error.is_none() && link.last_synced_at.is_none(),
                        "the second is untouched"
                    );
                }
            }
        });
    }

    /// A link asked for while the engine ends makes nothing: the stop is read before the calendar is made, so no
    /// request leaves and no link is saved (with the keychain off nothing is connected either, but the stop answers
    /// first).
    #[test]
    fn a_calendar_link_asked_while_the_engine_ends_makes_nothing() {
        crate::test_env::with_var_scoped("BUWIZ_NO_KEYCHAIN", Some("1"), || {
            let file = NamedTempFile::new().unwrap();
            let db = Database::open(file.path()).unwrap();
            let profile = test_profile();
            let tin = profile.tin.full();
            db.save_profile(profile).unwrap();
            let db = Arc::new(Mutex::new(db));

            let error = create_profile_calendar(db.clone(), &tin, None, &|| true).unwrap_err();
            assert!(
                error.to_string().contains("Buwiz Forms is ending"),
                "{error}"
            );
            assert!(
                db.lock()
                    .unwrap()
                    .get_profile_calendar_link(&tin)
                    .unwrap()
                    .is_none(),
                "no link"
            );

            let not_connected =
                create_profile_calendar(db.clone(), &tin, None, &|| false).unwrap_err();
            assert!(
                !not_connected.to_string().contains("ending"),
                "without the stop it goes on: {not_connected}"
            );
        });
    }

    /// Google's event calls, counted; every call succeeds.
    struct CountingCalendar(std::rc::Rc<std::cell::Cell<usize>>);

    impl CalendarEvents for CountingCalendar {
        fn create_event(
            &mut self,
            _calendar_id: &str,
            _body: &Value,
        ) -> Result<String, anyhow::Error> {
            self.0.set(self.0.get() + 1);
            Ok(format!("event-{}", self.0.get()))
        }

        fn update_event(
            &mut self,
            _calendar_id: &str,
            _event_id: &str,
            _body: &Value,
        ) -> Result<(), anyhow::Error> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }

        fn delete_event(
            &mut self,
            _calendar_id: &str,
            _event_id: &str,
        ) -> Result<(), anyhow::Error> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    /// Google API failure detail is external text: a sync error handed to the worker
    /// (and then stored/logged) masks compact TINs and addresses.
    struct FailingCalendar;

    impl CalendarEvents for FailingCalendar {
        fn create_event(
            &mut self,
            _calendar_id: &str,
            _body: &Value,
        ) -> Result<String, anyhow::Error> {
            Err(anyhow::anyhow!(
                "Google refused TIN 1234567890000; write payroll.team@example.com"
            ))
        }

        fn update_event(
            &mut self,
            _calendar_id: &str,
            _event_id: &str,
            _body: &Value,
        ) -> Result<(), anyhow::Error> {
            Err(anyhow::anyhow!(
                "Google refused TIN 1234567890000; write payroll.team@example.com"
            ))
        }

        fn delete_event(
            &mut self,
            _calendar_id: &str,
            _event_id: &str,
        ) -> Result<(), anyhow::Error> {
            Err(anyhow::anyhow!(
                "Google refused TIN 1234567890000; write payroll.team@example.com"
            ))
        }
    }

    #[test]
    fn google_calendar_error_text_is_masked_in_the_log_file() {
        let (_file, db) = test_database();
        let profile = test_profile();
        let tin = profile.tin.full();
        db.save_profile(profile.clone()).unwrap();
        let (desired, excluded) = build_desired_events(&db, &profile).unwrap();
        assert!(!desired.is_empty(), "one event to create");
        let db = Arc::new(Mutex::new(db));
        let mut google = FailingCalendar;
        let error = sync_snapshot(
            &db,
            &linked(&tin),
            desired,
            Vec::new(),
            excluded,
            &mut google,
            &|| false,
        )
        .unwrap_err();
        let text = crate::logging::log_text_after(|| {
            tracing::warn!("Google Calendar sync failed: {error}");
        });
        assert!(!error.to_string().contains("1234567890000"), "{error}");
        assert!(
            !error.to_string().contains("payroll.team@example.com"),
            "{error}"
        );
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
        assert!(text.contains("***-***-789-0000"), "{text}");
        assert!(text.contains("pa•••@example.com"), "{text}");
    }

    /// A stop inside one calendar's sync: checked before each call to Google, so after the call in flight nothing
    /// more is asked, the sync says it was cut short, and only what was made is mapped (the rest waits for the next
    /// sync). Before, one calendar's sync ran every create, update and delete to the end, holding the database.
    #[test]
    fn a_stop_inside_a_calendar_sync_ends_it_before_the_next_request() {
        let (_file, db) = test_database();
        let profile = test_profile();
        let tin = profile.tin.full();
        db.save_profile(profile.clone()).unwrap();
        db.save_profile_calendar_link(&linked(&tin)).unwrap();
        let (desired, excluded) = build_desired_events(&db, &profile).unwrap();
        assert!(desired.len() > 1, "more than one event to create");
        let db = Arc::new(Mutex::new(db));

        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut google = CountingCalendar(calls.clone());
        let stop = || calls.get() >= 1;
        let (report, stopped) = sync_snapshot(
            &db,
            &linked(&tin),
            desired,
            Vec::new(),
            excluded,
            &mut google,
            &stop,
        )
        .unwrap();

        assert!(stopped, "cut short");
        assert_eq!(calls.get(), 1, "no request after the stop");
        assert_eq!(report.inserted, 1);
        let mapped = db.lock().unwrap().list_calendar_event_links(&tin).unwrap();
        assert_eq!(mapped.len(), 1, "only the event made is mapped");

        let all = std::rc::Rc::new(std::cell::Cell::new(0));
        let (desired, _) = build_desired_events(&db.lock().unwrap(), &profile).unwrap();
        let wanted = desired.len();
        let (report, stopped) = sync_snapshot(
            &db,
            &linked(&tin),
            desired,
            Vec::new(),
            0,
            &mut CountingCalendar(all.clone()),
            &|| false,
        )
        .unwrap();
        assert!(!stopped);
        assert_eq!(
            (report.inserted, all.get()),
            (wanted, wanted),
            "nothing to stop it: every event"
        );
    }

    fn assert_external_calendar_log_masked(action: &str) {
        let error = external_calendar_error(anyhow::anyhow!(
            "google {action} failed for TIN 1234567890000; write payroll.team@example.com"
        ));
        let text = crate::logging::log_text_after(|| {
            tracing::warn!("calendar {action} failed: {error}");
        });
        assert!(!text.contains("1234567890000"), "{action}: {text}");
        assert!(
            !text.contains("payroll.team@example.com"),
            "{action}: {text}"
        );
    }

    #[test]
    fn google_connect_error_text_never_reaches_the_log_raw() {
        assert_external_calendar_log_masked("connect");
    }

    #[test]
    fn google_disconnect_error_text_never_reaches_the_log_raw() {
        assert_external_calendar_log_masked("disconnect");
    }

    #[test]
    fn google_create_error_text_never_reaches_the_log_raw() {
        assert_external_calendar_log_masked("create");
    }
}
