//! The local half of account profile-details sync (#1247): what the device
//! remembers of the account's details, the three-way merge that decides
//! every field, and the write outbox. The network shape stays in
//! `bir-submit::tins`; the server rules are the relay protocol's section 9.
//!
//! Memory per profile (`details_sync`): the account row id, the version and
//! the base — the details as last agreed with the account (what the device
//! last wrote or last applied). Pending writes live in `details_outbox` as
//! whole-object payloads, because the server's PUT replaces everything.

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::db::DbError;

/// The details fields, non-name. `None` is absent. For the branch facts an
/// empty string is different: it is the branch's deliberate blank override,
/// while an omitted key is what inheritance means. Taxpayer-level optional
/// text still treats empty as absent.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DetailsValues {
    pub taxpayer_type: Option<String>,
    pub registered_address: Option<String>,
    pub zip_code: Option<String>,
    pub rdo_code: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub line_of_business: Option<String>,
    pub birth_date: Option<String>,
}

impl std::fmt::Debug for DetailsValues {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DetailsValues(<redacted>)")
    }
}

pub const DETAILS_VALUE_FIELDS: [&str; 8] = [
    "taxpayer_type",
    "registered_address",
    "zip_code",
    "rdo_code",
    "phone",
    "email",
    "line_of_business",
    "birth_date",
];

/// Trimming exactly as the server does: surrounding whitespace goes, an
/// empty optional taxpayer-level text is absent.
pub fn normalize_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn normalized(value: &Value) -> Option<String> {
    value.as_str().and_then(normalize_text)
}

/// A branch fact keeps its deliberate blank: trimming can produce an empty
/// string, but the key's presence is the override. Only absence or null is
/// no answer from the branch.
fn normalized_branch_fact(value: &Value) -> Option<String> {
    value.as_str().map(|raw| raw.trim().to_owned())
}

/// Parse a details object as the account carries it. Names are the row's and
/// never read here; unknown fields are ignored (the server's list can grow).
pub fn values_from_json(details: &Value) -> DetailsValues {
    DetailsValues {
        taxpayer_type: normalized(&details["taxpayer_type"]),
        registered_address: normalized_branch_fact(&details["registered_address"]),
        zip_code: normalized_branch_fact(&details["zip_code"]),
        rdo_code: normalized_branch_fact(&details["rdo_code"]),
        phone: normalized_branch_fact(&details["phone"]),
        email: normalized_branch_fact(&details["email"]),
        line_of_business: normalized(&details["line_of_business"]),
        birth_date: normalized(&details["birth_date"]),
    }
}

/// The whole-object payload a PUT sends: every present field, nothing absent.
/// A present branch blank travels as an empty string so it cannot be mistaken
/// for inheritance on another device.
pub fn values_to_json(values: &DetailsValues) -> Value {
    let mut object = serde_json::Map::new();
    let mut put = |field: &str, value: &Option<String>| {
        if let Some(value) = value {
            object.insert(field.to_owned(), json!(value));
        }
    };
    put("taxpayer_type", &values.taxpayer_type);
    put("registered_address", &values.registered_address);
    put("zip_code", &values.zip_code);
    put("rdo_code", &values.rdo_code);
    put("phone", &values.phone);
    put("email", &values.email);
    put("line_of_business", &values.line_of_business);
    put("birth_date", &values.birth_date);
    Value::Object(object)
}

pub(crate) fn get<'a>(values: &'a DetailsValues, field: &str) -> &'a Option<String> {
    match field {
        "taxpayer_type" => &values.taxpayer_type,
        "registered_address" => &values.registered_address,
        "zip_code" => &values.zip_code,
        "rdo_code" => &values.rdo_code,
        "phone" => &values.phone,
        "email" => &values.email,
        "line_of_business" => &values.line_of_business,
        "birth_date" => &values.birth_date,
        _ => unreachable!("not a details field: {field}"),
    }
}

fn get_mut<'a>(values: &'a mut DetailsValues, field: &str) -> &'a mut Option<String> {
    match field {
        "taxpayer_type" => &mut values.taxpayer_type,
        "registered_address" => &mut values.registered_address,
        "zip_code" => &mut values.zip_code,
        "rdo_code" => &mut values.rdo_code,
        "phone" => &mut values.phone,
        "email" => &mut values.email,
        "line_of_business" => &mut values.line_of_business,
        "birth_date" => &mut values.birth_date,
        _ => unreachable!("not a details field: {field}"),
    }
}

/// One field the merge decided against the device: the account's value was
/// kept, and this is the typed value that was dropped. The person sees it and
/// can put it back with one tap.
#[derive(Clone, PartialEq, Eq)]
pub struct MergeLoss {
    pub field: String,
    /// The value typed on this device that the merge did not keep.
    pub dropped: Option<String>,
    /// The account's value that was kept.
    pub kept: Option<String>,
}

impl std::fmt::Debug for MergeLoss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeLoss")
            .field("field", &self.field)
            .field("dropped", &"<redacted>")
            .field("kept", &"<redacted>")
            .finish()
    }
}

/// The outcome of one three-way merge: the converged object the device and
/// the account both end with, whether a write is needed to get the account
/// there, and the typed values the merge did not keep.
#[derive(Clone, Default)]
pub struct MergeOutcome {
    pub values: DetailsValues,
    /// True when the converged object differs from what the account holds:
    /// these are the fields only this device changed, and they go up.
    pub write_needed: bool,
    pub losses: Vec<MergeLoss>,
}

impl std::fmt::Debug for MergeOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeOutcome")
            .field("values", &"<redacted>")
            .field("write_needed", &self.write_needed)
            .field("losses", &self.losses)
            .finish()
    }
}

/// The one merge rule, per field, over the base (what the account and this
/// device last agreed on), the local value and the account's value:
///
/// - only the account changed → the account's value replaces the local one;
/// - only the device changed → the local value stays and goes up in a write;
/// - both changed to the same value → converged, nothing to do;
/// - both changed differently → the account's value is kept everywhere and
///   the dropped local value becomes a visible merge notice.
pub fn merge_three_way(
    base: &DetailsValues,
    local: &DetailsValues,
    server: &DetailsValues,
) -> MergeOutcome {
    let mut outcome = MergeOutcome::default();
    let mut values = DetailsValues::default();
    for field in DETAILS_VALUE_FIELDS {
        let b = get(base, field);
        let l = get(local, field);
        let s = get(server, field);
        let merged = if l == b {
            // Locally untouched: whatever the account says now.
            s.clone()
        } else if s == b || s == l {
            // Only the device changed, or both changed to the same value.
            l.clone()
        } else {
            // Both changed differently: the account's value is kept.
            outcome.losses.push(MergeLoss {
                field: field.to_owned(),
                dropped: l.clone(),
                kept: s.clone(),
            });
            s.clone()
        };
        *get_mut(&mut values, field) = merged;
    }
    outcome.write_needed = values != *server;
    outcome.values = values;
    outcome
}

// ------------------------------------------------------------------ validation

/// The account server's email shape (buwiz-com src/account/profile_details.rs
/// `valid_email`), mirrored exactly so the client refuses up front what the
/// server would refuse: 254 bytes at most, no whitespace or control
/// characters, exactly one `@` with a non-empty local part, and a host with a
/// dot between two non-empty parts.
fn valid_email(email: &str) -> bool {
    if email.len() > 254
        || email
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') || domain.is_empty() {
        return false;
    }
    let Some((before, after)) = domain.split_once('.') else {
        return false;
    };
    !before.is_empty() && !after.is_empty()
}

/// The account server's phone shape (the same file's `valid_phone`), mirrored
/// exactly: 32 characters at most of digits and `+-(). `, one leading `+` at
/// most, then a Philippine mobile (09… or 639…), a Metro Manila landline
/// (eight digits, optionally behind 02, 632 or +632) or a provincial
/// landline (0 or 63, an area digit 3–8, one or two further area digits,
/// then seven digits).
fn valid_phone(phone: &str) -> bool {
    let phone = phone.trim();
    if phone.chars().count() > 32
        || !phone
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, ' ' | '+' | '-' | '(' | ')' | '.'))
    {
        return false;
    }
    let compact: String = phone
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == '+')
        .collect();
    if compact.matches('+').count() > 1 || compact.contains('+') && !compact.starts_with('+') {
        return false;
    }
    let digits: String = compact.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() == 11 && digits.starts_with("09")
        || digits.len() == 12 && digits.starts_with("639")
    {
        return true;
    }
    if digits.len() == 8
        || digits.len() == 10 && digits.starts_with("02")
        || digits.len() == 11 && digits.starts_with("632")
    {
        return true;
    }
    let provincial = |prefixed: &str, prefix: &str| {
        let Some(rest) = prefixed.strip_prefix(prefix) else {
            return false;
        };
        (rest.len() == 9 || rest.len() == 10)
            && matches!(rest.as_bytes().first(), Some(b'3'..=b'8'))
    };
    provincial(&digits, "0") || provincial(&digits, "63")
}

/// Validate one value against section 9's rules, mirrored client-side so a
/// refused value never holds back the others. `Ok(None)` means absent.
/// The error is the sentence the profile shows.
pub fn validate_value(
    field: &str,
    value: &str,
    taxpayer_type: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(text) = normalize_text(value) else {
        return Ok(None);
    };
    match field {
        "taxpayer_type" => match text.as_str() {
            "individual" | "corporation" | "partnership" | "cooperative" | "estate" | "trust" => {
                Ok(Some(text))
            }
            _ => Err("The taxpayer type is not one the account knows.".to_owned()),
        },
        "registered_address" => {
            if text.len() > 500 {
                return Err("The address can be 500 bytes at most.".to_owned());
            }
            Ok(Some(text))
        }
        "zip_code" => {
            if text.len() != 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err("The ZIP code must be exactly 4 digits.".to_owned());
            }
            Ok(Some(text))
        }
        "rdo_code" => {
            // The server uppercases before the list check, so a lowercase
            // code that the list carries is valid there and here.
            if crate::reference::get_rdo(&text.to_ascii_uppercase()).is_none() {
                return Err("The RDO must be a code in the official list.".to_owned());
            }
            Ok(Some(text))
        }
        "phone" => {
            if valid_phone(&text) {
                Ok(Some(text))
            } else {
                Err("The phone number must be a Philippine mobile or landline number.".to_owned())
            }
        }
        "email" => {
            if valid_email(&text) {
                Ok(Some(text))
            } else {
                Err("The email must be a name@host.domain address.".to_owned())
            }
        }
        "line_of_business" => {
            if text.len() > 200 {
                return Err("The line of business can be 200 bytes at most.".to_owned());
            }
            Ok(Some(text))
        }
        "birth_date" => {
            let Ok(date) = chrono::NaiveDate::parse_from_str(&text, "%Y-%m-%d") else {
                return Err("The birth date must be YYYY-MM-DD, a real date.".to_owned());
            };
            let today = chrono::Utc::now().date_naive();
            if date > today {
                return Err("The birth date cannot be in the future.".to_owned());
            }
            if taxpayer_type != Some("individual") {
                return Err("A birth date belongs to an individual's profile only.".to_owned());
            }
            Ok(Some(text))
        }
        _ => Err(format!("`{field}` is not a details field.")),
    }
}

/// The last agreed value a refused field carries in the payload. The account
/// already holds that value, so re-sending it never clears data merely because
/// this build's static list or rule is older than the server's. The one
/// exception is the cross-field birth-date rule: after the type stops being
/// individual no birth date can be part of a valid write, so only that field
/// is left out while the rest still save. Every other last-agreed value goes
/// back exactly as the account already holds it.
pub fn refusal_fallback(
    field: &str,
    merged: &DetailsValues,
    base: &DetailsValues,
) -> Option<String> {
    let fallback = get(base, field).clone()?;
    if field == "birth_date" && merged.taxpayer_type.as_deref() != Some("individual") {
        return None;
    }
    Some(fallback)
}

/// Split a merged object into what the account will take and what it refuses.
/// A refused field keeps its last agreed account value in the payload when one
/// exists, or is left out when it does not; the typed value stays on the
/// device with the refusal shown. `(payload, refusals)`.
pub fn split_refusals(
    merged: &DetailsValues,
    base: &DetailsValues,
) -> (DetailsValues, Vec<(String, String)>) {
    let mut payload = merged.clone();
    let mut refusals = Vec::new();
    for field in DETAILS_VALUE_FIELDS {
        let value = get(merged, field).clone().unwrap_or_default();
        if value.is_empty() {
            continue;
        }
        let type_context = if field == "birth_date" {
            merged.taxpayer_type.as_deref()
        } else {
            None
        };
        if let Err(reason) = validate_value(field, &value, type_context) {
            *get_mut(&mut payload, field) = refusal_fallback(field, merged, base);
            refusals.push((field.to_owned(), reason));
        }
    }
    (payload, refusals)
}

// ------------------------------------------------------------------ the tables

/// What the device remembers of one profile's account details.
#[derive(Clone, Default)]
pub struct DetailsMemory {
    pub row_id: Option<String>,
    pub version: u64,
    pub base: DetailsValues,
    /// Merge losses not yet seen, as a JSON array of {field, dropped, kept}.
    pub notice: Option<Value>,
}

impl std::fmt::Debug for DetailsMemory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DetailsMemory")
            .field("row_id", &self.row_id.as_deref().map(|_| "<redacted>"))
            .field("version", &self.version)
            .field("base", &"<redacted>")
            .field("notice", &self.notice.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

pub fn memory_read(
    conn: &rusqlite::Connection,
    tin: &str,
) -> Result<Option<DetailsMemory>, DbError> {
    let row: Option<(Option<String>, i64, String, Option<String>)> = conn
        .query_row(
            "SELECT row_id, version, base_json, notice_json FROM details_sync WHERE tin = ?1",
            [tin],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((row_id, version, base_json, notice_json)) = row else {
        return Ok(None);
    };
    let base = serde_json::from_str::<Value>(&base_json)
        .map(|value| values_from_json(&value))
        .unwrap_or_default();
    let notice = notice_json.and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    Ok(Some(DetailsMemory {
        row_id,
        version: version as u64,
        base,
        notice,
    }))
}

pub fn memory_write(
    conn: &rusqlite::Connection,
    tin: &str,
    row_id: Option<&str>,
    version: u64,
    base: &DetailsValues,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO details_sync (tin, row_id, version, base_json)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(tin) DO UPDATE SET row_id = ?2, version = ?3, base_json = ?4",
        params![
            tin,
            row_id,
            version as i64,
            values_to_json(base).to_string()
        ],
    )?;
    Ok(())
}

/// Forget a row entirely: the account no longer lists it.
pub fn memory_drop(conn: &rusqlite::Connection, tin: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM details_sync WHERE tin = ?1", [tin])?;
    Ok(())
}

pub fn memory_notice_write(
    conn: &rusqlite::Connection,
    tin: &str,
    notice: Option<&Value>,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE details_sync SET notice_json = ?2 WHERE tin = ?1",
        params![tin, notice.map(Value::to_string)],
    )?;
    Ok(())
}

/// Clear the notice once the person has seen it.
pub fn memory_notice_seen(conn: &rusqlite::Connection, tin: &str) -> Result<(), DbError> {
    memory_notice_write(conn, tin, None)
}

/// Queue or replace one profile's pending write. One row per profile, so a
/// second edit before the drain coalesces into the same write.
pub fn outbox_upsert(
    conn: &rusqlite::Connection,
    tin: &str,
    payload: &DetailsValues,
    base_version: u64,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO details_outbox (tin, payload_json, base_version, enqueued_at, attempts)
         VALUES (?1, ?2, ?3, datetime('now'), 0)
         ON CONFLICT(tin) DO UPDATE SET payload_json = ?2, base_version = ?3, enqueued_at = datetime('now'), attempts = 0",
        params![tin, values_to_json(payload).to_string(), base_version as i64],
    )?;
    Ok(())
}

pub fn outbox_drop(conn: &rusqlite::Connection, tin: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM details_outbox WHERE tin = ?1", [tin])?;
    Ok(())
}

/// The key inside a stored outbox payload that carries the fields the account
/// already refused for this write, each with its refusal sentence. The PUT
/// body never holds it — `values_from_json` reads only the details fields —
/// so it travels inside the device's own row until the answered write drops.
pub const OUTBOX_CARRIED_REFUSALS_KEY: &str = "_refusals";

/// The refusals a stored payload carries, oldest first.
pub fn carried_refusals(payload_json: &str) -> Vec<(String, String)> {
    serde_json::from_str::<Value>(payload_json)
        .ok()
        .and_then(|value| value.get(OUTBOX_CARRIED_REFUSALS_KEY).cloned())
        .and_then(|value| value.as_object().cloned())
        .map(|object| {
            object
                .into_iter()
                .filter_map(|(field, reason)| reason.as_str().map(|r| (field, r.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

/// [`outbox_upsert`] carrying refusals the account already gave this write.
/// A server refusal swaps the payload to the last agreed fallback, so the
/// retry validates clean — without the carry nothing would remember the
/// typed value was substituted, and applying the answer would erase it. A
/// fresh local edit's plain upsert rewrites the row without the key, exactly
/// as the new decision deserves.
pub fn outbox_upsert_with_refusals(
    conn: &rusqlite::Connection,
    tin: &str,
    payload: &DetailsValues,
    base_version: u64,
    refusals: &[(String, String)],
) -> Result<(), DbError> {
    let mut json = values_to_json(payload);
    if !refusals.is_empty() {
        let object: serde_json::Map<String, Value> = refusals
            .iter()
            .map(|(field, reason)| (field.clone(), Value::from(reason.clone())))
            .collect();
        json[OUTBOX_CARRIED_REFUSALS_KEY] = Value::Object(object);
    }
    conn.execute(
        "INSERT INTO details_outbox (tin, payload_json, base_version, enqueued_at, attempts)
         VALUES (?1, ?2, ?3, datetime('now'), 0)
         ON CONFLICT(tin) DO UPDATE SET payload_json = ?2, base_version = ?3, enqueued_at = datetime('now'), attempts = 0",
        params![tin, json.to_string(), base_version as i64],
    )?;
    Ok(())
}

/// One pending write as queued: `(tin, payload, base_version, payload_json, enqueued_at)`.
pub type OutboxEntry = (String, DetailsValues, u64, String, String);

/// Every pending write, oldest first. The raw payload and the queue time come back
/// exactly as stored so the drain can tell whether the row it sent is still the row
/// the table holds.
pub fn outbox_list(conn: &rusqlite::Connection) -> Result<Vec<OutboxEntry>, DbError> {
    let rows = conn
        .prepare("SELECT tin, payload_json, base_version, enqueued_at FROM details_outbox WHERE attempts >= 0 ORDER BY enqueued_at")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut entries = Vec::new();
    for (tin, payload, version, enqueued_at) in rows {
        let value = match serde_json::from_str::<Value>(&payload) {
            Ok(value) if value.is_object() => value,
            _ => {
                // A row the device itself cannot parse as a details object is
                // quarantined, never turned into an empty whole-object PUT.
                // `attempts = -1` keeps it out of every later drain while preserving
                // the corrupt bytes for diagnosis; the next local edit's upsert
                // replaces the payload and resets attempts to zero.
                conn.execute(
                    "UPDATE details_outbox SET attempts = -1 WHERE tin = ?1 AND payload_json = ?2 AND enqueued_at = ?3",
                    params![tin, payload, enqueued_at],
                )?;
                continue;
            }
        };
        entries.push((
            tin,
            values_from_json(&value),
            version as u64,
            payload,
            enqueued_at,
        ));
    }
    Ok(entries)
}

/// Drop the row only when it still holds exactly what was sent: the same
/// payload queued at the same time. An edit saved while its write was in
/// flight re-queued the row with a new payload and time, so the row stays
/// and the drain loops to send it next.
pub fn outbox_drop_if_unchanged(
    conn: &rusqlite::Connection,
    tin: &str,
    payload_json: &str,
    enqueued_at: &str,
) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM details_outbox WHERE tin = ?1 AND payload_json = ?2 AND enqueued_at = ?3",
        params![tin, payload_json, enqueued_at],
    )?;
    Ok(())
}

/// Move a kept row's base version forward without touching its payload,
/// queue time or attempts: the answer the drain just got is the version the
/// next write must build on, and an edit saved while it was in flight keeps
/// its own payload and place.
pub fn outbox_rebase(
    conn: &rusqlite::Connection,
    tin: &str,
    base_version: u64,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE details_outbox SET base_version = ?2 WHERE tin = ?1",
        params![tin, base_version as i64],
    )?;
    Ok(())
}

pub fn outbox_attempt(conn: &rusqlite::Connection, tin: &str) -> Result<(), DbError> {
    conn.execute(
        "UPDATE details_outbox SET attempts = attempts + 1 WHERE tin = ?1",
        [tin],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn values(zip: Option<&str>, email: Option<&str>, lob: Option<&str>) -> DetailsValues {
        DetailsValues {
            zip_code: zip.map(str::to_owned),
            email: email.map(str::to_owned),
            line_of_business: lob.map(str::to_owned),
            ..DetailsValues::default()
        }
    }

    #[test]
    fn only_the_server_changed_replaces_the_local_value() {
        let base = values(Some("1600"), None, None);
        let local = values(Some("1600"), None, None);
        let server = values(Some("1100"), None, None);
        let outcome = merge_three_way(&base, &local, &server);
        assert_eq!(outcome.values.zip_code.as_deref(), Some("1100"));
        assert!(!outcome.write_needed);
        assert!(outcome.losses.is_empty());
    }

    #[test]
    fn only_the_device_changed_goes_up_in_a_write() {
        let base = values(Some("1600"), None, None);
        let local = values(Some("1100"), None, None);
        let server = values(Some("1600"), None, None);
        let outcome = merge_three_way(&base, &local, &server);
        assert_eq!(outcome.values.zip_code.as_deref(), Some("1100"));
        assert!(outcome.write_needed);
        assert!(outcome.losses.is_empty());
    }

    #[test]
    fn both_changed_keeps_the_account_value_and_names_the_dropped_one() {
        let base = values(Some("1600"), None, None);
        let local = values(Some("1100"), None, None);
        let server = values(Some("1200"), None, None);
        let outcome = merge_three_way(&base, &local, &server);
        assert_eq!(outcome.values.zip_code.as_deref(), Some("1200"));
        assert!(
            !outcome.write_needed,
            "the account already holds the kept value"
        );
        assert_eq!(
            outcome.losses,
            vec![MergeLoss {
                field: "zip_code".to_owned(),
                dropped: Some("1100".to_owned()),
                kept: Some("1200".to_owned()),
            }]
        );
    }

    #[test]
    fn both_changed_to_the_same_value_converges_silently() {
        let base = values(Some("1600"), None, None);
        let local = values(Some("1100"), None, None);
        let server = values(Some("1100"), None, None);
        let outcome = merge_three_way(&base, &local, &server);
        assert_eq!(outcome.values.zip_code.as_deref(), Some("1100"));
        assert!(!outcome.write_needed);
        assert!(outcome.losses.is_empty());
    }

    #[test]
    fn different_fields_on_the_two_sides_converge_in_one_object() {
        let base = values(Some("1600"), Some("a@x.test"), None);
        let local = values(Some("1100"), Some("a@x.test"), None);
        let server = values(Some("1600"), Some("b@x.test"), None);
        let outcome = merge_three_way(&base, &local, &server);
        assert_eq!(
            outcome.values.zip_code.as_deref(),
            Some("1100"),
            "device's field"
        );
        assert_eq!(
            outcome.values.email.as_deref(),
            Some("b@x.test"),
            "account's field"
        );
        assert!(outcome.write_needed, "the zip still goes up");
        assert!(outcome.losses.is_empty());
    }

    #[test]
    fn branch_blanks_are_distinct_from_absent_inheritance() {
        let parsed = values_from_json(&json!({"zip_code": "  ", "email": null}));
        assert_eq!(parsed.zip_code.as_deref(), Some(""));
        assert_eq!(parsed.email, None);
        let parsed = values_from_json(&json!({"zip_code": " 1600 "}));
        assert_eq!(
            parsed.zip_code.as_deref(),
            Some("1600"),
            "trimmed like the server"
        );
    }

    #[test]
    fn a_refused_value_carries_the_base_value_in_the_payload() {
        let base = values(Some("1600"), None, None);
        let mut merged = values(Some("12345"), None, None);
        merged.line_of_business = Some("Consulting".to_owned());
        let (payload, refusals) = split_refusals(&merged, &base);
        assert_eq!(
            payload.zip_code.as_deref(),
            Some("1600"),
            "last agreed, not the refusal"
        );
        assert_eq!(
            payload.line_of_business.as_deref(),
            Some("Consulting"),
            "the rest still saves"
        );
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].0, "zip_code");
    }

    #[test]
    fn a_refused_value_with_no_base_is_left_out() {
        let base = DetailsValues::default();
        let merged = values(Some("12345"), None, None);
        let (payload, _) = split_refusals(&merged, &base);
        assert_eq!(payload.zip_code, None);
    }

    #[test]
    fn an_account_value_this_build_cannot_validate_is_resent_not_cleared() {
        let mut base = values(Some("1600"), None, None);
        base.rdo_code = Some("999".to_owned());
        let mut merged = base.clone();
        merged.registered_address = Some("2 New Street".to_owned());
        let (payload, refusals) = split_refusals(&merged, &base);
        assert_eq!(
            payload.rdo_code.as_deref(),
            Some("999"),
            "the account's own value goes back unchanged instead of being cleared"
        );
        assert_eq!(
            payload.registered_address.as_deref(),
            Some("2 New Street"),
            "the valid edit still saves"
        );
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].0, "rdo_code");
    }

    #[test]
    fn an_invalid_account_birth_date_is_resent_while_the_type_stays_individual() {
        let mut base = values(Some("1600"), None, None);
        base.taxpayer_type = Some("individual".to_owned());
        base.birth_date = Some("not-a-date".to_owned());
        let merged = base.clone();
        let (payload, refusals) = split_refusals(&merged, &base);
        assert_eq!(payload.birth_date.as_deref(), Some("not-a-date"));
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].0, "birth_date");
    }

    #[test]
    fn a_refused_birth_date_drops_only_that_field_when_the_type_changed() {
        let mut base = values(Some("1600"), None, None);
        base.taxpayer_type = Some("individual".to_owned());
        base.birth_date = Some("1990-01-15".to_owned());
        let mut merged = base.clone();
        merged.taxpayer_type = Some("corporation".to_owned());
        merged.zip_code = Some("1100".to_owned());
        let (payload, refusals) = split_refusals(&merged, &base);
        assert_eq!(payload.birth_date, None, "the refused field drops");
        assert_eq!(
            payload.taxpayer_type.as_deref(),
            Some("corporation"),
            "the valid type still saves"
        );
        assert_eq!(
            payload.zip_code.as_deref(),
            Some("1100"),
            "the valid detail still saves"
        );
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].0, "birth_date");
    }

    #[test]
    fn validation_rules() {
        assert!(validate_value("zip_code", "1600", None).unwrap().is_some());
        assert!(validate_value("zip_code", "16001", None).is_err());
        assert!(validate_value("rdo_code", "040", None).unwrap().is_some());
        assert!(validate_value("rdo_code", "999", None).is_err());
        assert!(validate_value("email", "a@b.co", None).unwrap().is_some());
        assert!(validate_value("email", "not-an-email", None).is_err());
        assert!(
            validate_value("phone", "09170000000", None)
                .unwrap()
                .is_some()
        );
        assert!(validate_value("phone", "123", None).is_err());
        assert!(
            validate_value("birth_date", "1990-01-15", Some("individual"))
                .unwrap()
                .is_some()
        );
        assert!(validate_value("birth_date", "1990-01-15", Some("corporation")).is_err());
        assert!(validate_value("birth_date", "1990-13-45", Some("individual")).is_err());
        assert!(validate_value("birth_date", "2999-01-01", Some("individual")).is_err());
    }

    /// Every phone rule is the account server's own rule (buwiz-com
    /// src/account/profile_details.rs `valid_phone`), so the client refuses
    /// up front what the server would refuse. `011234567` is the rule-drift
    /// case: the older landline rule took it, the server never has.
    #[test]
    fn phone_validation_matches_the_server() {
        for valid in [
            // Mobile: 09…, 639… or +639….
            "09171234567",
            "639171234567",
            "+639171234567",
            "0917 123 4567",
            // Metro Manila landline: eight digits, optionally behind 02, 632 or +632.
            "81234567",
            "0281234567",
            "63281234567",
            "+63281234567",
            "(02) 8123-4567",
            // Provincial landline: 0 or 63, an area digit 3–8, then the rest.
            "0321234567",
            "03421234567",
            "63321234567",
        ] {
            assert!(
                validate_value("phone", valid, None).is_ok(),
                "{valid} should be valid"
            );
        }
        for invalid in [
            "011234567", // the drift case: nine digits behind 01 is nothing
            "123",
            "091712345678",   // twelve digits is not a mobile unless 639…
            "02123456789",    // eleven digits behind 02 is not Metro Manila
            "0191234567",     // provincial area digit must be 3–8
            "+6391712345678", // too long for a mobile
            "09+171234567",   // the + is not leading
            "++639171234567", // two pluses
            "0917-abc-defg",  // letters
        ] {
            assert!(
                validate_value("phone", invalid, None).is_err(),
                "{invalid} should be refused"
            );
        }
    }

    /// The server's email shape: exactly one `@`, a non-empty local part, a
    /// host with a dot between non-empty parts, no whitespace or control
    /// characters, 254 bytes at most.
    #[test]
    fn email_validation_matches_the_server() {
        for valid in ["a@b.co", "name.last@host.domain.ph", "a+x@b.ph"] {
            assert!(
                validate_value("email", valid, None).is_ok(),
                "{valid} should be valid"
            );
        }
        for invalid in [
            "not-an-email",
            "@host.com",
            "name@",
            "name@host",
            "name@.com",
            "name@host.",
            "a@b@c.com", // two at signs
            "na me@host.com",
            "na\tme@host.com",
        ] {
            assert!(
                validate_value("email", invalid, None).is_err(),
                "{invalid} should be refused"
            );
        }
        assert!(validate_value("email", &format!("{}@h.ph", "n".repeat(240)), None).is_ok());
        assert!(validate_value("email", &format!("{}@h.ph", "n".repeat(250)), None).is_err());
    }

    /// The server's ZIP rule, exactly four digits; its RDO rule uppercases
    /// before the official list.
    #[test]
    fn zip_and_rdo_validation_match_the_server() {
        assert!(validate_value("zip_code", "1600", None).is_ok());
        for invalid in ["160", "16001", "abcd", "16 0"] {
            assert!(
                validate_value("zip_code", invalid, None).is_err(),
                "{invalid} should be refused"
            );
        }
        assert!(validate_value("rdo_code", "040", None).is_ok());
        assert!(validate_value("rdo_code", "999", None).is_err());
    }

    #[test]
    fn outbox_and_memory_roundtrip() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let conn = &db.conn;
        assert!(memory_read(conn, "12345678900000").unwrap().is_none());
        let base = values(Some("1600"), None, None);
        memory_write(
            conn,
            "12345678900000",
            Some("profile-123456789-00000"),
            3,
            &base,
        )
        .unwrap();
        let memory = memory_read(conn, "12345678900000").unwrap().unwrap();
        assert_eq!(memory.version, 3);
        assert_eq!(memory.row_id.as_deref(), Some("profile-123456789-00000"));
        assert_eq!(memory.base.zip_code.as_deref(), Some("1600"));

        let payload = values(Some("1100"), Some("a@x.test"), None);
        outbox_upsert(conn, "12345678900000", &payload, 3).unwrap();
        let listed = outbox_list(conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].1.zip_code.as_deref(), Some("1100"));
        assert_eq!(listed[0].2, 3);
        // A second edit coalesces.
        let payload2 = values(Some("1200"), Some("a@x.test"), None);
        outbox_upsert(conn, "12345678900000", &payload2, 3).unwrap();
        let listed = outbox_list(conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].1.zip_code.as_deref(), Some("1200"));
        outbox_drop(conn, "12345678900000").unwrap();
        assert!(outbox_list(conn).unwrap().is_empty());
    }

    /// A refusal the account gave a write rides inside the stored payload so
    /// the retry — whose payload now validates clean — still knows which
    /// typed values the answer must not overwrite. The carry never reaches
    /// the account: the wire payload is rebuilt from the values alone.
    #[test]
    fn carried_refusals_roundtrip_inside_the_stored_payload() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let conn = &db.conn;
        let payload = values(Some("1100"), Some("a@x.test"), None);
        let refusals = vec![(
            "phone".to_owned(),
            "The phone number must be a Philippine mobile or landline number.".to_owned(),
        )];
        outbox_upsert_with_refusals(conn, "12345678900000", &payload, 3, &refusals).unwrap();
        let listed = outbox_list(conn).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            carried_refusals(&listed[0].3),
            refusals,
            "the stored payload carries the refusal"
        );
        assert_eq!(
            listed[0].1.zip_code.as_deref(),
            Some("1100"),
            "the values parse exactly as a plain write's"
        );
        assert!(
            !values_to_json(&listed[0].1)
                .to_string()
                .contains(OUTBOX_CARRIED_REFUSALS_KEY),
            "the rebuilt wire payload never carries the key"
        );
        // No refusals means the key is absent, not empty.
        outbox_upsert_with_refusals(conn, "12345678900000", &payload, 3, &[]).unwrap();
        let listed = outbox_list(conn).unwrap();
        assert!(carried_refusals(&listed[0].3).is_empty());
        assert!(!listed[0].3.contains(OUTBOX_CARRIED_REFUSALS_KEY));
    }

    #[test]
    fn personal_details_debug_output_is_redacted() {
        let details = values(Some("1100"), Some("person@example.test"), None);
        let shown = format!("{details:?}");
        assert!(!shown.contains("1100"));
        assert!(!shown.contains("person@example.test"));
        let loss = MergeLoss {
            field: "email".to_owned(),
            dropped: Some("person@example.test".to_owned()),
            kept: Some("other@example.test".to_owned()),
        };
        let shown = format!("{loss:?}");
        assert!(!shown.contains("person@example.test"));
        assert!(!shown.contains("other@example.test"));
        let memory = DetailsMemory {
            row_id: Some("row-secret".to_owned()),
            version: 3,
            base: details,
            notice: None,
        };
        assert!(!format!("{memory:?}").contains("row-secret"));
    }

    #[test]
    fn an_unparseable_outbox_payload_is_quarantined_and_never_listed() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let conn = &db.conn;
        conn.execute(
            "INSERT INTO details_outbox (tin, payload_json, base_version, enqueued_at, attempts)
             VALUES ('12345678900000', '{not json', 3, datetime('now'), 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO details_outbox (tin, payload_json, base_version, enqueued_at, attempts)
             VALUES ('12345678900001', 'null', 3, datetime('now'), 0)",
            [],
        )
        .unwrap();

        assert!(outbox_list(conn).unwrap().is_empty());
        let attempts: Vec<i64> = conn
            .prepare("SELECT attempts FROM details_outbox ORDER BY tin")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            attempts,
            vec![-1, -1],
            "corrupt rows are quarantined, not deleted, whether invalid JSON or a non-object"
        );
        let payload = values(Some("1100"), None, None);
        outbox_upsert(conn, "12345678900000", &payload, 3).unwrap();
        let listed = outbox_list(conn).unwrap();
        assert_eq!(
            listed.len(),
            1,
            "a new valid edit replaces the quarantined bytes"
        );
        assert_eq!(listed[0].1.zip_code.as_deref(), Some("1100"));
    }
}
