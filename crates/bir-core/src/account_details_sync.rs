//! Applying account details sync on the device (#1247): reading the local
//! values the merge compares, writing merged values back, running the merge
//! for the account's rows during sync, and queueing writes after local edits.
//!
//! The merge rule itself lives in [`crate::account_details`]; the network
//! shape in `bir-submit::tins`. Everything here is room-database work only,
//! so the verbs and the drain can share it and the tests need no server.

use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use crate::account_details::{
    DetailsValues, get, memory_read, memory_write, merge_three_way, normalize_text, outbox_upsert,
    values_from_json,
};
use crate::db::{Database, DbError};

/// The server spells taxpayer types lowercase; the device stores its own
/// encoding. These two are the only translation points.
pub fn type_to_server(taxpayer_type: &crate::profile::TaxpayerType) -> String {
    use crate::profile::TaxpayerType as T;
    match taxpayer_type {
        T::Individual => "individual",
        T::Corporation => "corporation",
        T::Partnership => "partnership",
        T::Cooperative => "cooperative",
        T::Estate => "estate",
        T::Trust => "trust",
    }
    .to_owned()
}

pub fn type_from_server(raw: &str) -> Option<crate::profile::TaxpayerType> {
    use crate::profile::TaxpayerType as T;
    match raw {
        "individual" => Some(T::Individual),
        "corporation" => Some(T::Corporation),
        "partnership" => Some(T::Partnership),
        "cooperative" => Some(T::Cooperative),
        "estate" => Some(T::Estate),
        "trust" => Some(T::Trust),
        _ => None,
    }
}

fn conv<T>(result: Result<T, crate::tax_profile::TaxProfileError>) -> Result<T, DbError> {
    result.map_err(|error| DbError::Other(error.to_string()))
}

fn root_of_tin(tin: &str) -> &str {
    tin.get(..9).unwrap_or(tin)
}

/// The line of business the write rule reads: the value of the newest year
/// that has one, else the flat profile field a year with no records would
/// fall back to. Screen state plays no part: the newest year is the newest
/// stored record, wherever the person is looking.
fn local_line_of_business(
    conn: &rusqlite::Connection,
    tin: &str,
    data_json: &Value,
) -> Result<Option<String>, DbError> {
    let rows = conn
        .prepare("SELECT facts_json FROM year_facts WHERE tin = ?1 ORDER BY taxable_year DESC")?
        .query_map([tin], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for raw in rows {
        if let Ok(facts) = serde_json::from_str::<Value>(&raw)
            && let Some(lob) = facts
                .get("line_of_business")
                .and_then(Value::as_str)
                .and_then(normalize_text)
        {
            return Ok(Some(lob));
        }
    }
    Ok(data_json
        .get("line_of_business")
        .and_then(Value::as_str)
        .and_then(normalize_text))
}

/// The details values this device currently holds for one branch row, in the
/// server's spelling. Inherited branch facts read resolved, because the
/// account row is what the person sees for that branch.
pub fn local_details_values(
    conn: &rusqlite::Connection,
    tin: &str,
) -> Result<Option<DetailsValues>, DbError> {
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT data_json, branch_json FROM profiles WHERE tin = ?1",
            [tin],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((data_json, _)) = row else {
        return Ok(None);
    };
    let data: Value = serde_json::from_str(&data_json).unwrap_or_default();
    let facts = conv(crate::db::taxpayers::resolved_facts_on(conn, tin))?.unwrap_or_default();
    let inherited_keys = conv(crate::db::taxpayers::inherited_profile_keys_on(conn, tin))?;
    let head = head_office_tin(tin);
    let fact = |key: &str, value: &str| {
        let trimmed = value.trim();
        if trimmed.is_empty() && (head || inherited_keys.contains(key)) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    };
    let (mut taxpayer_type, birth_date) =
        conv(crate::db::taxpayers::type_birth_on(conn, root_of_tin(tin)))?;
    // A type the person never confirmed is the default, not a typed value:
    // it must not write itself up over the account's silence.
    let confirmed = data
        .get("taxpayer_type_confirmed")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if !confirmed {
        taxpayer_type = None;
    }
    let line_of_business = local_line_of_business(conn, tin, &data)?;
    Ok(Some(DetailsValues {
        taxpayer_type: taxpayer_type.as_ref().map(type_to_server),
        registered_address: fact("registered_address", &facts.registered_address),
        zip_code: fact("zip_code", &facts.zip_code),
        rdo_code: fact("rdo_code", &facts.rdo_code),
        phone: fact("phone", &facts.phone),
        email: fact("email", &facts.email),
        line_of_business,
        birth_date: birth_date.map(|date| date.to_string()),
    }))
}

fn head_office_tin(tin: &str) -> bool {
    match tin.get(9..) {
        None | Some("") => true,
        Some(code) => crate::tax_profile::is_head_office_code(code),
    }
}

/// The name this device may offer for the account row. The head office row
/// carries the taxpayer's registered name. A branch offers its settings label
/// only while a branch edit's rename is still unagreed: creation, import and
/// account-adopted labels are local display data, not rename requests. The
/// copied `full_name` on a branch profile is never such a name.
pub fn local_account_name(
    conn: &rusqlite::Connection,
    tin: &str,
) -> Result<Option<String>, DbError> {
    let head = head_office_tin(tin);
    if head {
        let name: Option<String> = conn
            .query_row(
                "SELECT json_extract(data_json, '$.full_name') FROM profiles WHERE tin = ?1",
                [tin],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        return Ok(name.and_then(|name| normalize_text(&name)));
    }
    if !conv(crate::db::taxpayers::branch_settings_name_edit_pending_on(
        conn, tin,
    ))? {
        return Ok(None);
    }
    conv(crate::db::taxpayers::branch_settings_name_on(conn, tin))
        .map(|name| name.and_then(|name| normalize_text(&name)))
}

/// Inherited branch facts are a view of the head office, not this branch's
/// answer. Inferred inheritance is passive: for merge and write comparison it
/// stands at the account's last agreed value, so a resolved head-office value
/// is not uploaded as though the branch had overridden the account row with
/// it. An explicit Inherit choice is different: it is the branch having no
/// account answer at all, so the merge can clear an account override.
fn neutralize_inherited_values(
    conn: &rusqlite::Connection,
    tin: &str,
    local: &mut DetailsValues,
    base: &DetailsValues,
) -> Result<(), DbError> {
    let (inherited, explicit) = conv(crate::db::taxpayers::inheritance_profile_keys_on(conn, tin))?;
    for key in inherited {
        if crate::account_details::DETAILS_VALUE_FIELDS.contains(&key.as_str()) {
            let value = if explicit.contains(&key) {
                None
            } else {
                get(base, &key).clone()
            };
            match key.as_str() {
                "registered_address" => local.registered_address = value,
                "zip_code" => local.zip_code = value,
                "rdo_code" => local.rdo_code = value,
                "phone" => local.phone = value,
                "email" => local.email = value,
                _ => {}
            }
        }
    }
    Ok(())
}

/// Write the merged values back onto the device. Only what changed moves;
/// the type and birth date land on the taxpayer row and propagate to every
/// branch profile of the root, as a typed edit would. Returns true when the
/// device changed.
pub fn apply_details_values(
    conn: &rusqlite::Connection,
    tin: &str,
    merged: &DetailsValues,
) -> Result<bool, DbError> {
    apply_details_values_skipping(conn, tin, merged, &[])
}

/// [`apply_details_values`] leaving every field named in `skip` exactly as
/// typed. The drain applies the server's answer with the refused fields
/// skipped: the write carried their last agreed fallback, so the answer
/// repeats a value the person already overtyped — rewriting it would erase
/// the value the refusal notice asks them to correct.
pub fn apply_details_values_skipping(
    conn: &rusqlite::Connection,
    tin: &str,
    merged: &DetailsValues,
    skip: &[&str],
) -> Result<bool, DbError> {
    let Some(local) = local_details_values(conn, tin)? else {
        return Ok(false);
    };
    let mut changed = false;
    // Branch facts: an inherited key whose merged value is still absent keeps
    // following the head office. Once the account carries a value for that
    // key, the value is this branch's own answer: write it and end that key's
    // inheritance in the same row write. A device cannot have a local edit for
    // a key while the key is still marked inherited.
    let inherited = conv(crate::db::taxpayers::inherited_profile_keys_on(conn, tin))?;
    let is_head = head_office_tin(tin);
    let mut updates = Vec::new();
    let mut adopts_inherited = false;
    let mut turns_inherited: Vec<&str> = Vec::new();
    for (key, value) in [
        ("registered_address", &merged.registered_address),
        ("zip_code", &merged.zip_code),
        ("phone", &merged.phone),
        ("email", &merged.email),
        ("rdo_code", &merged.rdo_code),
    ] {
        if skip.contains(&key) {
            continue;
        }
        if inherited.contains(key) {
            if let Some(text) = value {
                updates.push((key, Value::from(text.clone())));
                adopts_inherited = true;
            }
            continue;
        }
        let current = match key {
            "registered_address" => &local.registered_address,
            "zip_code" => &local.zip_code,
            "phone" => &local.phone,
            "email" => &local.email,
            _ => &local.rdo_code,
        };
        if current != value {
            if value.is_none() && !is_head {
                // Absent on the account is inheritance, never an owned blank:
                // another device choosing Inherit clears the account key, and
                // this device follows the head office again rather than
                // writing the omission back as its own empty answer.
                turns_inherited.push(key);
            } else {
                updates.push((key, Value::from(value.clone().unwrap_or_default())));
            }
        }
    }
    if !turns_inherited.is_empty() {
        conv(crate::db::taxpayers::write_inherited_profile_keys_pub(
            conn,
            tin,
            &turns_inherited,
        ))?;
        changed = true;
    }
    if !updates.is_empty() {
        if adopts_inherited {
            conv(crate::db::taxpayers::write_owned_profile_keys_pub(
                conn, tin, &updates,
            ))?;
        } else {
            conv(crate::db::taxpayers::write_profile_keys_pub(
                conn, tin, &updates,
            ))?;
        }
        changed = true;
        if is_head && let Some(root) = tin.get(..9) {
            // The branches' inherited copies of these facts are caches of the
            // head office's value: an account-driven write here must refresh
            // them, or the branch rows keep exporting the stale value.
            conv(crate::db::taxpayers::refresh_inherited_caches_pub(
                conn, root,
            ))?;
        }
    }
    if !is_head && let Some(root) = tin.get(..9) {
        // A branch that keeps or gains inherited facts must hold the head
        // office's value in its cache, not a blank: the merge itself writes
        // nothing for an inherited key whose account value stays absent, so
        // without this refresh a fresh import's branch rows export empty
        // facts while the resolution shows the head office's. The refresh
        // cannot wait for a head-office update in the same merge — a merge
        // that changes nothing on the head office is the common case.
        let still_inherited = conv(crate::db::taxpayers::inherited_profile_keys_on(conn, tin))?;
        if !still_inherited.is_empty() {
            conv(crate::db::taxpayers::refresh_inherited_caches_pub(
                conn, root,
            ))?;
        }
    }
    if !skip.contains(&"line_of_business") && local.line_of_business != merged.line_of_business {
        conv(crate::db::taxpayers::write_account_line_of_business_on(
            conn,
            tin,
            merged.line_of_business.as_deref(),
        ))?;
        changed = true;
    }
    let local_type = local.taxpayer_type.as_deref().and_then(type_from_server);
    let merged_type = merged.taxpayer_type.as_deref().and_then(type_from_server);
    let merged_birth = merged
        .birth_date
        .as_deref()
        .and_then(|raw| chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok());
    let local_birth = local
        .birth_date
        .as_deref()
        .and_then(|raw| chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok());
    let profile_birth_json: Option<String> = conn
        .query_row(
            "SELECT data_json FROM profiles WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?;
    let profile_birth = profile_birth_json
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|data| {
            data.get("birth_date")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .and_then(|raw| chrono::NaiveDate::parse_from_str(&raw, "%Y-%m-%d").ok());
    // Type and birth live once on the taxpayer row, but every profile keeps
    // the flat copy forms read. A fresh import can seed the taxpayer from the
    // head office before this branch merges, leaving the root value already
    // correct while this branch copy is still empty. Copy it anyway. A
    // skipped field keeps its typed value: measuring it against itself here
    // leaves it out of the write entirely.
    let birth_skipped = skip.contains(&"birth_date");
    let merged_type = if skip.contains(&"taxpayer_type") {
        local_type.clone()
    } else {
        merged_type
    };
    let merged_birth = if birth_skipped {
        local_birth
    } else {
        merged_birth
    };
    // A skipped birth must not write at all, so its flat-copy mismatch is no
    // trigger either: the propagation rewrites every branch profile's copy
    // and would erase the typed value the person is asked to correct.
    let birth_copy_trigger = !birth_skipped && profile_birth != merged_birth;
    if local_type != merged_type || local_birth != merged_birth || birth_copy_trigger {
        conv(crate::db::taxpayers::write_type_birth_on(
            conn,
            root_of_tin(tin),
            merged_type.as_ref(),
            merged_birth,
        ))?;
        changed = true;
    }
    Ok(changed)
}

/// The row ordering for type and birth reads: the head-office row first,
/// else the lowest branch.
fn type_birth_source<'a>(rows: &[&'a bir_submit::AccountTin]) -> Vec<&'a bir_submit::AccountTin> {
    let mut ordered: Vec<_> = rows.to_vec();
    ordered.sort_by(|a, b| {
        let a_head = crate::tax_profile::is_head_office_code(a.key.branch());
        let b_head = crate::tax_profile::is_head_office_code(b.key.branch());
        b_head
            .cmp(&a_head)
            .then_with(|| a.key.branch().cmp(b.key.branch()))
    });
    ordered
}

fn server_type_birth(rows: &[&bir_submit::AccountTin]) -> (Option<String>, Option<String>) {
    let ordered = type_birth_source(rows);
    let find = |pick: fn(&DetailsValues) -> &Option<String>| {
        ordered.iter().find_map(|row| {
            row.details
                .as_ref()
                .map(|details| pick(&values_from_json(details)).clone())
                .filter(|value| value.is_some())
                .flatten()
        })
    };
    (
        find(|values| &values.taxpayer_type),
        find(|values| &values.birth_date),
    )
}

/// Merge one account row's details into the device, write the memory and
/// queue the write when the converged object differs from the account's.
/// Shared by the sync path (every row the account lists) and the drain's
/// conflict handling. `server` already carries the canonical type and birth.
pub fn merge_one_row(
    conn: &rusqlite::Connection,
    tin: &str,
    row_id: &str,
    version: u64,
    server: &DetailsValues,
    registered_name: Option<&str>,
    state: Option<&str>,
) -> Result<bool, DbError> {
    merge_one_row_with_type_base(
        conn,
        tin,
        row_id,
        version,
        server,
        registered_name,
        state,
        None,
    )
}

/// Whether the type on the taxpayer row is one the person never confirmed:
/// the default a fresh profile starts with. An unconfirmed type is no local
/// change at all — the device has no opinion of its own — so the merge and
/// the write test measure the type against the base as if untouched, and the
/// account's type can never be removed by a profile nobody chose a type for.
fn type_unconfirmed(conn: &rusqlite::Connection, tin: &str) -> bool {
    let raw: Option<String> = conn
        .query_row(
            "SELECT data_json FROM profiles WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let confirmed = raw
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|data| data.get("taxpayer_type_confirmed").and_then(Value::as_bool))
        .unwrap_or(true);
    !confirmed
}

/// [`merge_one_row`] with the root's agreed type and birth as the base for
/// those two fields: they are the taxpayer's, so a branch row that is new to
/// this device still measures change against what the root last agreed.
/// Returns `(write_needed, device_changed)`.
#[allow(clippy::too_many_arguments)]
fn merge_one_row_effect(
    conn: &rusqlite::Connection,
    tin: &str,
    row_id: &str,
    version: u64,
    server: &DetailsValues,
    registered_name: Option<&str>,
    state: Option<&str>,
    type_birth_base: Option<(Option<String>, Option<String>)>,
) -> Result<(bool, bool), DbError> {
    let memory_row = memory_read(conn, tin)?;
    let memory_existed = memory_row.is_some();
    let memory = memory_row.unwrap_or_default();
    let (base_name_before_merge, _) = memory_companions(conn, tin)?;
    let mut base = memory.base;
    if let Some((base_type, base_birth)) = type_birth_base {
        base.taxpayer_type = base_type;
        base.birth_date = base_birth;
    }
    let Some(mut local) = local_details_values(conn, tin)? else {
        return Ok((false, false));
    };
    if local.taxpayer_type.is_none() && type_unconfirmed(conn, tin) {
        local.taxpayer_type = base.taxpayer_type.clone();
    }
    neutralize_inherited_values(conn, tin, &mut local, &base)?;
    let outcome = merge_three_way(&base, &local, server);
    let device_changed = apply_details_values(conn, tin, &outcome.values)?;
    // The base is the account's details as read — what the device and the
    // account last agreed the account holds — never the merged target: a
    // local change still waiting for its write must keep measuring against
    // the account's own value, or the next read would call it unchanged and
    // hand the field back to the server.
    write_memory_full(conn, tin, row_id, version, server, registered_name, state)?;
    if !memory_existed && !head_office_tin(tin) {
        // The first memory row is the first name baseline this device has
        // agreed with the account. A label edit already typed before that
        // baseline cannot be a rename measured against it, so its pending
        // provenance ends here rather than becoming a write on the next sync.
        conv(crate::db::taxpayers::clear_branch_settings_name_edit_on(
            conn, tin,
        ))?;
    }
    if !outcome.losses.is_empty() {
        add_merge_notice(conn, tin, &outcome.losses)?;
    }
    // The write test is the payload the account would actually get: a value
    // the validator refuses travels as its last agreed one, so a merged
    // object whose only changes can never go up would rewrite the same
    // object forever — a version bump and a repeated notice a sync, for
    // nothing. Correcting the value makes it valid, and then it goes.
    let (payload, refusals) = crate::account_details::split_refusals(&outcome.values, server);
    let write_needed = outcome.write_needed && payload != *server;
    if !refusals.is_empty() {
        add_refusal_notice(conn, tin, &refusals)?;
    }
    // Rename intent is measured against the name this device last agreed with
    // the account before this merge, not the server name just written into the
    // memory. A branch label also needs edit provenance: a creation or import
    // label may differ from the registered name without being a rename request.
    let is_head = head_office_tin(tin);
    let branch_label = if is_head {
        None
    } else {
        conv(crate::db::taxpayers::branch_settings_name_on(conn, tin))?
            .and_then(|name| normalize_text(&name))
    };
    // A label edited back to the previously agreed account name is agreed
    // again, even before any write. Clearing that provenance keeps the
    // cancelled edit from becoming a later rename request.
    if !is_head
        && branch_label
            .as_deref()
            .is_some_and(|label| base_name_before_merge.as_deref() == Some(label))
    {
        conv(crate::db::taxpayers::clear_branch_settings_name_edit_on(
            conn, tin,
        ))?;
    }
    let (_, current_row_state) = memory_companions(conn, tin)?;
    let local_name = local_account_name(conn, tin)?;
    let rename_pending = memory_existed
        && current_row_state.as_deref() == Some("unverified")
        && local_name
            .as_deref()
            .is_some_and(|local_name| base_name_before_merge.as_deref() != Some(local_name));
    if !rename_pending
        && !is_head
        && let Some(server_name) = registered_name
    {
        // The account name can seed a branch that has no local label yet, but
        // it never overwrites one. A label is local user data even when the
        // row is verified and can never carry it as its registered name.
        if branch_label.is_none() {
            conv(crate::db::taxpayers::adopt_branch_settings_name_on(
                conn,
                tin,
                server_name,
            ))?;
        }
    }
    if write_needed {
        outbox_upsert(conn, tin, &outcome.values, version)?;
    } else if rename_pending {
        // A rename-only write has no difference in the eight details values,
        // but it still needs a row for the drain to carry `registered_name`.
        // Keep the queued payload when it already matches the merge, moving only
        // its base version forward; a conflict merge replaces it with the merged
        // details. Either way the rename is never deleted merely because the
        // details half converged.
        let queued_matches = crate::account_details::outbox_list(conn)?
            .into_iter()
            .find(|(row_tin, _, _, _, _)| row_tin == tin)
            .is_some_and(|(_, payload, _, _, _)| payload == outcome.values);
        if queued_matches {
            crate::account_details::outbox_rebase(conn, tin, version)?;
        } else {
            outbox_upsert(conn, tin, &outcome.values, version)?;
        }
    } else {
        // Nothing needs to go up: a row still queued for this TIN is stale —
        // what it carried either just converged or can never be written.
        crate::account_details::outbox_drop(conn, tin)?;
    }
    Ok((write_needed || rename_pending, device_changed))
}

/// [`merge_one_row`] with the root's agreed type and birth as the base for
/// those two fields. The bool is whether a write is queued.
#[allow(clippy::too_many_arguments)]
pub fn merge_one_row_with_type_base(
    conn: &rusqlite::Connection,
    tin: &str,
    row_id: &str,
    version: u64,
    server: &DetailsValues,
    registered_name: Option<&str>,
    state: Option<&str>,
    type_birth_base: Option<(Option<String>, Option<String>)>,
) -> Result<bool, DbError> {
    Ok(merge_one_row_effect(
        conn,
        tin,
        row_id,
        version,
        server,
        registered_name,
        state,
        type_birth_base,
    )?
    .0)
}

/// The base object in memory keeps the row's name and state beside the
/// values, so the write payload can decide whether a rename may go up. They
/// are reserved keys: the value parser ignores them, exactly as it ignores
/// the server's own names in a details answer.
pub fn write_memory_full(
    conn: &rusqlite::Connection,
    tin: &str,
    row_id: &str,
    version: u64,
    base: &DetailsValues,
    registered_name: Option<&str>,
    state: Option<&str>,
) -> Result<(), DbError> {
    memory_write(conn, tin, Some(row_id), version, base)?;
    let mut object = crate::account_details::values_to_json(base);
    if let Some(name) = registered_name {
        object["registered_name"] = Value::from(name);
    }
    if let Some(state) = state {
        object["row_state"] = Value::from(state);
    }
    conn.execute(
        "UPDATE details_sync SET base_json = ?2 WHERE tin = ?1",
        params![tin, object.to_string()],
    )?;
    // Once the account-agreed name is the label the branch visibly carries,
    // there is no outstanding rename edit. This is what clears a user rename
    // after its PUT succeeds, and it also covers the account already having
    // the same name before the write was ever sent.
    if !head_office_tin(tin)
        && let Some(agreed) = registered_name.and_then(normalize_text)
        && conv(crate::db::taxpayers::branch_settings_name_on(conn, tin))?
            .and_then(|name| normalize_text(&name))
            .as_deref()
            == Some(agreed.as_str())
    {
        conv(crate::db::taxpayers::clear_branch_settings_name_edit_on(
            conn, tin,
        ))?;
    }
    Ok(())
}

/// The reserved companions the memory carries beside the base values.
pub fn memory_companions(
    conn: &rusqlite::Connection,
    tin: &str,
) -> Result<(Option<String>, Option<String>), DbError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT base_json FROM details_sync WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?;
    let object = raw
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .unwrap_or_default();
    Ok((
        object
            .get("registered_name")
            .and_then(Value::as_str)
            .map(str::to_owned),
        object
            .get("row_state")
            .and_then(Value::as_str)
            .map(str::to_owned),
    ))
}

fn add_merge_notice(
    conn: &rusqlite::Connection,
    tin: &str,
    losses: &[crate::account_details::MergeLoss],
) -> Result<(), DbError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT notice_json FROM details_sync WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let mut notice = existing
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for loss in losses {
        // A dropped value still waiting to be seen keeps its place: merging
        // over it unseen would hide what the device gave up first.
        notice.entry(loss.field.clone()).or_insert_with(|| {
            serde_json::json!({
                "kind": "merge",
                "dropped": loss.dropped,
                "kept": loss.kept,
            })
        });
    }
    crate::account_details::memory_notice_write(conn, tin, Some(&Value::Object(notice)))
}

/// A refusal the drain could not write stays visible beside the merges.
pub fn add_refusal_notice(
    conn: &rusqlite::Connection,
    tin: &str,
    refusals: &[(String, String)],
) -> Result<(), DbError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT notice_json FROM details_sync WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let mut notice = existing
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for (field, reason) in refusals {
        notice.insert(
            field.clone(),
            serde_json::json!({
                "kind": "refused",
                "reason": reason,
            }),
        );
    }
    crate::account_details::memory_notice_write(conn, tin, Some(&Value::Object(notice)))
}

/// The merge pass for every row of one root, inside the sync transaction.
/// Type and birth date come from the head-office row first, else the lowest
/// branch, for every row of the root alike (they are the taxpayer's, written
/// to every row).
pub fn merge_rows_for_root(
    conn: &rusqlite::Connection,
    rows: &[&bir_submit::AccountTin],
) -> Result<usize, DbError> {
    let (server_type, server_birth) = server_type_birth(rows);
    let mut device_changed = 0;
    // The base for the type and the birth date is the root's, read from the
    // first row of the root that remembers one: a branch new to this device
    // must not treat the root's chosen type as a both-changed conflict.
    let mut type_birth_base = None;
    for row in type_birth_source(rows) {
        let branch = match crate::tax_profile::normalize_branch_code(row.key.branch()) {
            Ok(code) => code,
            Err(_) => continue,
        };
        let tin = format!("{}{}", row.key.root(), branch);
        if let Some(memory) = memory_read(conn, &tin)? {
            type_birth_base = Some((
                memory.base.taxpayer_type.clone(),
                memory.base.birth_date.clone(),
            ));
            break;
        }
    }
    for row in rows {
        // Details live on the account's own rows. A row another account owns
        // approved, or one carrying a live share, is never written and never
        // merged from: its details are not the signed-in account's to keep.
        // Any memory and queued write it earned while it was still the
        // account's own goes with the row's change of state, so nothing the
        // device typed there is sent where it no longer belongs.
        if row.owned_elsewhere || row.shared.is_some() {
            let branch = crate::tax_profile::normalize_branch_code(row.key.branch())
                .unwrap_or_else(|_| row.key.branch().to_owned());
            let tin = format!("{}{}", row.key.root(), branch);
            crate::account_details::memory_drop(conn, &tin)?;
            crate::account_details::outbox_drop(conn, &tin)?;
            continue;
        }
        let branch = match crate::tax_profile::normalize_branch_code(row.key.branch()) {
            Ok(code) => code,
            Err(_) => continue,
        };
        let tin = format!("{}{}", row.key.root(), branch);
        let exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM profiles WHERE tin = ?1",
                [&tin],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count > 0)
            .unwrap_or(false);
        if !exists {
            continue;
        }
        // A row with no details object was not read: the contract always
        // answers an object (empty, version 0, when nothing is saved), so a
        // missing one is no answer. The merge must not measure against an
        // empty server object it invented — it would wipe every value the
        // device holds. Memory and the profile stay untouched for the row.
        let Some(details) = row.details.as_ref() else {
            continue;
        };
        let mut server = values_from_json(details);
        server.taxpayer_type = server_type.clone();
        server.birth_date = server_birth.clone();
        let version = row.details_version.unwrap_or(0);
        let state = format!("{:?}", row.status).to_lowercase();
        let (_, changed) = merge_one_row_effect(
            conn,
            &tin,
            &row.id,
            version,
            &server,
            Some(row.registered_name.trim()),
            Some(&state),
            type_birth_base.clone(),
        )?;
        if changed {
            device_changed += 1;
        }
    }
    Ok(device_changed)
}

/// Whether this device has typed a different non-empty name for an
/// unverified account row. Details values do not carry the row's name, so
/// enqueueing and profile sync both need this explicit companion check.
pub fn local_rename_pending(conn: &rusqlite::Connection, tin: &str) -> Result<bool, DbError> {
    let (base_name, row_state) = memory_companions(conn, tin)?;
    if row_state.as_deref() != Some("unverified") {
        return Ok(false);
    }
    let Some(local_name) = local_account_name(conn, tin)? else {
        return Ok(false);
    };
    Ok(base_name.as_deref() != Some(local_name.as_str()))
}

/// Queue one row's write after a local edit, when the account lists the TIN
/// (the memory carries its row id) and the local values differ from what the
/// device last agreed with the account. A row the account does not list
/// queues nothing: the profile stays on this device only. Returns true when
/// a write was queued.
pub fn enqueue_details_write(conn: &rusqlite::Connection, tin: &str) -> Result<bool, DbError> {
    let Some(memory) = memory_read(conn, tin)? else {
        return Ok(false);
    };
    if memory.row_id.as_deref().is_none_or(str::is_empty) {
        return Ok(false);
    }
    let Some(mut local) = local_details_values(conn, tin)? else {
        return Ok(false);
    };
    if local.taxpayer_type.is_none() && type_unconfirmed(conn, tin) {
        local.taxpayer_type = memory.base.taxpayer_type.clone();
    }
    neutralize_inherited_values(conn, tin, &mut local, &memory.base)?;
    let rename_pending = local_rename_pending(conn, tin)?;
    if local == memory.base && !rename_pending {
        // A value typed and then changed back while its write still waited
        // leaves the row holding the middle value: the write would send what
        // the profile no longer says. The drop matches merge_one_row's.
        crate::account_details::outbox_drop(conn, tin)?;
        return Ok(false);
    }
    // A change the account would only ever carry as its last agreed value is
    // no change the account can take: the write would bump the version for
    // nothing and the next sync would queue it again. The refusal is marked
    // beside the value instead, and correcting it is what queues. A pending
    // rename still needs the row queued even when the eight values are equal.
    let (payload, refusals) = crate::account_details::split_refusals(&local, &memory.base);
    if payload == memory.base && !rename_pending {
        if !refusals.is_empty() {
            add_refusal_notice(conn, tin, &refusals)?;
        }
        crate::account_details::outbox_drop(conn, tin)?;
        return Ok(false);
    }
    outbox_upsert(conn, tin, &local, memory.version)?;
    Ok(true)
}

/// Queue the write for every row of the root the account lists, after a
/// taxpayer-level edit (the type, birth date or name belongs to every row).
pub fn enqueue_root_details_writes(
    conn: &rusqlite::Connection,
    root: &str,
) -> Result<usize, DbError> {
    let tins: Vec<String> = conn
        .prepare("SELECT tin FROM details_sync WHERE substr(tin, 1, 9) = ?1")?
        .query_map([root], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut queued = 0;
    for tin in tins {
        if enqueue_details_write(conn, &tin)? {
            queued += 1;
        }
    }
    Ok(queued)
}

/// One tap re-applies a dropped local value the merge did not keep: the
/// value becomes a fresh local change for its field. The caller enqueues
/// the write afterwards.
pub fn apply_dropped_value(
    conn: &rusqlite::Connection,
    tin: &str,
    field: &str,
    text: &str,
) -> Result<bool, DbError> {
    match field {
        "registered_address" | "zip_code" | "phone" | "email" | "rdo_code" => {
            conv(crate::db::taxpayers::write_profile_keys_pub(
                conn,
                tin,
                &[(field, Value::from(text.to_owned()))],
            ))?;
        }
        "line_of_business" => {
            conv(crate::db::taxpayers::write_account_line_of_business_on(
                conn,
                tin,
                normalize_text(text).as_deref(),
            ))?;
        }
        "taxpayer_type" => {
            let Some(parsed) = type_from_server(text) else {
                return Ok(false);
            };
            let (_, birth) = conv(crate::db::taxpayers::type_birth_on(conn, root_of_tin(tin)))?;
            conv(crate::db::taxpayers::write_type_birth_on(
                conn,
                root_of_tin(tin),
                Some(&parsed),
                birth,
            ))?;
        }
        "birth_date" => {
            let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") else {
                return Ok(false);
            };
            let (taxpayer_type, _) =
                conv(crate::db::taxpayers::type_birth_on(conn, root_of_tin(tin)))?;
            conv(crate::db::taxpayers::write_type_birth_on(
                conn,
                root_of_tin(tin),
                taxpayer_type.as_ref(),
                Some(date),
            ))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `Database` conveniences for the verbs.
pub fn enqueue_after_save(db: &Database, tin: &str) -> Result<bool, DbError> {
    enqueue_details_write(&db.conn, tin)
}

pub fn enqueue_root_after_save(db: &Database, root: &str) -> Result<usize, DbError> {
    enqueue_root_details_writes(&db.conn, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account_details::{memory_read, outbox_list};
    use bir_submit::{AccountTin, TinKey};
    use serde_json::json;

    fn row_with_details(
        root: &str,
        branch: &str,
        name: &str,
        details: serde_json::Value,
        version: u64,
    ) -> AccountTin {
        AccountTin {
            id: format!("row-{root}-{branch}"),
            key: TinKey::parse(&format!("{root}{branch}")).unwrap(),
            registered_name: name.to_owned(),
            status: bir_submit::TinStatus::Unverified,
            can_send: false,
            next: bir_submit::Next::Wait,
            message: None,
            test_only: false,
            reasons: Vec::new(),
            note: None,
            action_url: None,
            owned_elsewhere: false,
            access_request: None,
            shared: None,
            details: Some(details),
            details_version: Some(version),
            details_updated_at: Some(100),
            confirmation_email: None,
            copy: None,
        }
    }

    fn full_details() -> serde_json::Value {
        json!({
            "taxpayer_type": "individual",
            "registered_address": "1 Rizal St, Quezon City",
            "zip_code": "1100",
            "rdo_code": "039",
            "phone": "09171234567",
            "email": "juan@example.com",
            "line_of_business": "Services",
            "birth_date": "1990-01-02",
        })
    }

    fn open() -> crate::db::Database {
        crate::db::Database::open_in_memory_for_tests().unwrap()
    }

    fn profile_facts(db: &crate::db::Database, tin: &str) -> serde_json::Value {
        let raw: String = db
            .connection()
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = ?1",
                [tin],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }

    fn inheriting_branch_db() -> (crate::db::Database, &'static str) {
        let db = open();
        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123-456-789".into(),
            name: "Acme".into(),
            taxpayer_type: crate::profile::TaxpayerType::Individual,
            birth_date: None,
            head_office: crate::tax_profile::BranchFacts {
                rdo_code: "039".into(),
                registered_address: "1 Rizal St, Quezon City".into(),
                zip_code: "1100".into(),
                phone: "09171234567".into(),
                email: "head@example.com".into(),
            },
        })
        .unwrap();
        db.create_branch(
            "123456789",
            crate::tax_profile::NewBranch {
                branch_code: "00001".into(),
                name: "Acme North Store".into(),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        (db, "12345678900001")
    }

    fn head_details() -> serde_json::Value {
        json!({
            "taxpayer_type": "individual",
            "registered_address": "1 Rizal St, Quezon City",
            "zip_code": "1100",
            "rdo_code": "039",
            "phone": "09171234567",
            "email": "head@example.com",
            "line_of_business": "Services",
            "birth_date": "1990-01-02",
        })
    }

    fn head_and_branch_rows(
        branch_name: &str,
        branch_details: serde_json::Value,
        version: u64,
    ) -> Vec<AccountTin> {
        vec![
            row_with_details("123456789", "00000", "Acme", head_details(), version),
            row_with_details("123456789", "00001", branch_name, branch_details, version),
        ]
    }

    #[test]
    fn applying_account_values_adopts_inherited_keys_the_account_carries() {
        let db = open();
        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123-456-789".into(),
            name: "Juan Dela Cruz".into(),
            taxpayer_type: crate::profile::TaxpayerType::Individual,
            birth_date: None,
            head_office: crate::tax_profile::BranchFacts {
                rdo_code: "039".into(),
                registered_address: "Quezon City".into(),
                zip_code: "1100".into(),
                phone: "09170000000".into(),
                email: "head@example.com".into(),
            },
        })
        .unwrap();
        db.create_branch(
            "123456789",
            crate::tax_profile::NewBranch {
                branch_code: "00001".into(),
                name: "Store 00001".into(),
                fields: std::collections::BTreeMap::from([(
                    crate::tax_profile::BranchField::Email,
                    crate::tax_profile::FieldSetting::Override("branch@example.com".into()),
                )]),
            },
        )
        .unwrap();
        let branch = "12345678900001";
        let mut merged = DetailsValues {
            taxpayer_type: Some("individual".to_owned()),
            email: Some("new@example.com".to_owned()),
            ..DetailsValues::default()
        };
        apply_details_values(db.connection(), branch, &merged).unwrap();
        let facts = profile_facts(&db, branch);
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("1100"),
            "an inherited key whose account value is absent keeps the head-office cache"
        );
        assert_eq!(
            facts["email"].as_str(),
            Some("new@example.com"),
            "an owned key still applies"
        );

        merged.zip_code = Some("9999".to_owned());
        apply_details_values(db.connection(), branch, &merged).unwrap();
        let facts = profile_facts(&db, branch);
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("9999"),
            "an account-carried value becomes the branch's own answer"
        );
        merged.email = Some("again@example.com".to_owned());
        apply_details_values(db.connection(), branch, &merged).unwrap();
        let raw: String = db
            .connection()
            .query_row(
                "SELECT branch_json FROM profiles WHERE tin = ?1",
                [branch],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            !raw.contains("zip_code"),
            "the adopted key is no longer inherited: {raw}"
        );
    }

    /// Correction C: a fresh device signs in, reads details, and queues no
    /// write. The base is the account's details as read.
    #[test]
    fn fresh_device_sync_queues_no_write() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "a fresh device must not write"
        );
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        assert_eq!(memory.version, 7);
        assert_eq!(memory.base.zip_code.as_deref(), Some("1100"));
        assert_eq!(memory.base.rdo_code.as_deref(), Some("039"));
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(facts["zip_code"].as_str(), Some("1100"));
        assert_eq!(
            facts["registered_address"].as_str(),
            Some("1 Rizal St, Quezon City")
        );
    }

    /// Correction C: two devices in step exchange no writes on a second sync.
    /// Values compare trimmed; a branch blank remains a value of its own.
    #[test]
    fn second_sync_in_step_queues_no_write() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "a second in-step sync must not write"
        );
    }

    /// A server value adopted onto a formerly inheriting branch is not a
    /// local edit and never uploads on the next sync. This is the second-device
    /// failure shape: inheritance is only a local view, while the account row
    /// itself carries the branch's value.
    #[test]
    fn adopted_server_values_never_enter_the_outbox_on_the_second_sync() {
        let (db, branch) = inheriting_branch_db();
        let mut branch_details = head_details();
        branch_details["email"] = json!("branch@account.test");
        let rows = head_and_branch_rows("Acme North Store", branch_details, 3);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the adopted account email must not become a queued branch edit"
        );
        let memory = memory_read(db.connection(), branch).unwrap().unwrap();
        assert_eq!(memory.base.email.as_deref(), Some("branch@account.test"));

        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: None,
                fields: std::collections::BTreeMap::from([(
                    crate::tax_profile::BranchField::ZipCode,
                    crate::tax_profile::FieldSetting::Override("2222".into()),
                )]),
            },
        )
        .unwrap();
        assert!(enqueue_details_write(db.connection(), branch).unwrap());
        let queued = outbox_list(db.connection()).unwrap();
        let row = queued
            .iter()
            .find(|(tin, _, _, _, _)| tin == branch)
            .expect("the owned ZIP edit queues");
        assert_eq!(row.1.zip_code.as_deref(), Some("2222"));
        assert_eq!(
            row.1.email.as_deref(),
            Some("branch@account.test"),
            "the whole-object write carries the adopted account value, not the inherited head-office email"
        );
    }

    /// The two-device inherited-key failure: device B first imports the branch
    /// while the account carries no branch email, so email follows the head
    /// office. Device A then writes its branch override. B's next read must
    /// adopt that account value as the branch's own fact, end inheritance for
    /// email, and record the same base without writing it back.
    #[test]
    fn device_b_adopts_device_a_server_value_for_an_inherited_key() {
        let db = open();
        let branch = "12345678900001";
        let first = head_and_branch_rows("Acme North Store", json!({}), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &first).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email"),
            "the first import marks the absent account email inherited"
        );
        assert_eq!(
            profile_facts(&db, branch)["email"].as_str(),
            Some("head@example.com"),
            "the imported branch cache follows the head office from the start"
        );

        // Saving the branch form sends the visible Inherit state again. That
        // is not a new Inherit choice, so the inferred inheritance must still
        // follow the account value when one arrives.
        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: None,
                fields: std::collections::BTreeMap::from([(
                    crate::tax_profile::BranchField::Email,
                    crate::tax_profile::FieldSetting::Inherit,
                )]),
            },
        )
        .unwrap();

        let second = head_and_branch_rows(
            "Acme North Store",
            json!({"email": "branch@example.com"}),
            4,
        );
        crate::account_profile_sync::sync_account_profiles(&db, &second).unwrap();

        assert_eq!(
            profile_facts(&db, branch)["email"].as_str(),
            Some("branch@example.com"),
            "the server override replaces the inherited head-office email"
        );
        let inherited =
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch).unwrap();
        assert!(
            !inherited.contains("email"),
            "the adopted value is the branch's own"
        );
        assert!(
            inherited.contains("zip_code"),
            "keys still absent from the account stay inherited"
        );
        let resolved = db.get_branch(branch).unwrap().unwrap();
        assert_eq!(
            resolved.facts[&crate::tax_profile::BranchField::Email].value,
            "branch@example.com"
        );
        assert!(!resolved.facts[&crate::tax_profile::BranchField::Email].inherited);
        assert!(resolved.facts[&crate::tax_profile::BranchField::ZipCode].inherited);
        let memory = memory_read(db.connection(), branch).unwrap().unwrap();
        assert_eq!(memory.base.email.as_deref(), Some("branch@example.com"));
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "adopting the server's value is not a local edit to write back"
        );
    }

    /// The exact re-enable probe: after an account override exists, choosing
    /// Inherit is the local decision that the branch has no account answer.
    /// A refresh that still carries the old override must not adopt it back;
    /// the queued whole-object write omits the key, and once the account is
    /// clear the branch remains inherited.
    #[test]
    fn explicit_inherit_clears_an_account_override_and_survives_refresh() {
        let db = open();
        let branch = "12345678900001";
        let rows = head_and_branch_rows(
            "Acme North Store",
            json!({"email": "branch@example.com"}),
            3,
        );
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            !crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email"),
            "the imported account override starts owned"
        );

        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: None,
                fields: std::collections::BTreeMap::from([(
                    crate::tax_profile::BranchField::Email,
                    crate::tax_profile::FieldSetting::Inherit,
                )]),
            },
        )
        .unwrap();
        assert!(enqueue_details_write(db.connection(), branch).unwrap());
        let queued = outbox_list(db.connection()).unwrap();
        let row = queued
            .iter()
            .find(|(tin, _, _, _, _)| tin == branch)
            .expect("the Inherit choice queues its write");
        assert_eq!(row.1.email, None);
        assert!(
            !row.3.contains("\"email\""),
            "omitting email is what clears the account override: {}",
            row.3
        );

        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email"),
            "the refresh must not adopt the stale override back"
        );
        assert_eq!(
            profile_facts(&db, branch)["email"].as_str(),
            Some("head@example.com")
        );
        assert_eq!(
            outbox_list(db.connection()).unwrap().len(),
            1,
            "the clear write is still queued until the account converges"
        );

        let cleared = head_and_branch_rows("Acme North Store", json!({}), 4);
        crate::account_profile_sync::sync_account_profiles(&db, &cleared).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email")
        );
        assert_eq!(
            db.get_branch(branch).unwrap().unwrap().facts[&crate::tax_profile::BranchField::Email]
                .value,
            "head@example.com"
        );
        assert!(outbox_list(db.connection()).unwrap().is_empty());
        let memory = memory_read(db.connection(), branch).unwrap().unwrap();
        assert_eq!(memory.base.email, None);
    }

    /// A blank override is present on the wire as an empty string, not as an
    /// omitted inherited key. The fresh import therefore owns the blank while
    /// the fields the account does not name still infer inheritance.
    #[test]
    fn deliberate_blank_branch_override_round_trips_to_a_fresh_import() {
        let db = open();
        let branch = "12345678900001";
        let rows = head_and_branch_rows("Acme North Store", json!({}), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email")
        );

        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: None,
                fields: std::collections::BTreeMap::from([(
                    crate::tax_profile::BranchField::Email,
                    crate::tax_profile::FieldSetting::Override(String::new()),
                )]),
            },
        )
        .unwrap();
        assert!(enqueue_details_write(db.connection(), branch).unwrap());
        let queued = outbox_list(db.connection()).unwrap();
        let row = queued
            .iter()
            .find(|(tin, _, _, _, _)| tin == branch)
            .expect("the blank override queues its write");
        assert_eq!(row.1.email.as_deref(), Some(""));
        let wire = crate::account_details::values_to_json(&row.1);
        assert_eq!(wire["email"], json!(""));

        let fresh = open();
        let imported_rows = head_and_branch_rows("Acme North Store", wire, 4);
        crate::account_profile_sync::sync_account_profiles(&fresh, &imported_rows).unwrap();
        let imported = fresh.get_branch(branch).unwrap().unwrap();
        assert_eq!(
            imported.facts[&crate::tax_profile::BranchField::Email].value,
            ""
        );
        assert!(
            !imported.facts[&crate::tax_profile::BranchField::Email].inherited,
            "the empty string is the branch's own blank, not inheritance"
        );
        assert!(
            imported.facts[&crate::tax_profile::BranchField::ZipCode].inherited,
            "a genuinely omitted field still infers inheritance"
        );
        assert!(outbox_list(fresh.connection()).unwrap().is_empty());
    }

    /// The cross-device Inherit probe: device B last agreed the branch email
    /// was its owned `branch@example.com`; device A's Inherit choice then
    /// clears the account key. B's next read must turn the key back into
    /// inheritance — absent on the account is never an owned blank — and the
    /// sync after that must not queue the omission as a blank write.
    #[test]
    fn absent_account_key_turns_an_owned_value_back_into_inheritance() {
        let db = open();
        let branch = "12345678900001";
        let owned = head_and_branch_rows(
            "Acme North Store",
            json!({"email": "branch@example.com"}),
            3,
        );
        crate::account_profile_sync::sync_account_profiles(&db, &owned).unwrap();
        assert!(
            !crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email"),
            "the imported account override starts owned"
        );

        let cleared = head_and_branch_rows("Acme North Store", json!({}), 4);
        crate::account_profile_sync::sync_account_profiles(&db, &cleared).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email"),
            "absent on the account is inheritance, not an owned blank"
        );
        let resolved = db.get_branch(branch).unwrap().unwrap();
        assert_eq!(
            resolved.facts[&crate::tax_profile::BranchField::Email].value,
            "head@example.com",
            "the branch follows the head office again"
        );
        assert!(resolved.facts[&crate::tax_profile::BranchField::Email].inherited);
        assert!(
            !resolved.facts[&crate::tax_profile::BranchField::Email]
                .value
                .is_empty(),
            "the visible cache is the head office's value, never a blank"
        );
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "following the account's absence is not a local edit"
        );

        crate::account_profile_sync::sync_account_profiles(&db, &cleared).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the second sync must not queue the omission back as a blank"
        );
        let memory = memory_read(db.connection(), branch).unwrap().unwrap();
        assert_eq!(memory.base.email, None);
        let resolved = db.get_branch(branch).unwrap().unwrap();
        assert!(resolved.facts[&crate::tax_profile::BranchField::Email].inherited);
    }

    /// The stale-cache probe: the account carries a new head-office email and
    /// the merge writes it onto the head-office row. Every inheriting
    /// branch's cached copy must move with it, or the branch data_json — and
    /// the safety-copy export that reads it — keeps the old address forever.
    #[test]
    fn a_head_office_account_write_refreshes_inherited_branch_caches() {
        let (db, branch) = inheriting_branch_db();
        let first = head_and_branch_rows("Acme North Store", json!({}), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &first).unwrap();
        assert!(
            crate::db::taxpayers::inherited_profile_keys_on(db.connection(), branch)
                .unwrap()
                .contains("email")
        );
        assert_eq!(
            profile_facts(&db, branch)["email"].as_str(),
            Some("head@example.com"),
            "the locally created branch's cache starts at the head office's value"
        );

        let mut moved_head = head_details();
        moved_head["email"] = json!("new-head@example.com");
        let second = vec![
            row_with_details("123456789", "00000", "Acme", moved_head, 4),
            row_with_details("123456789", "00001", "Acme North Store", json!({}), 4),
        ];
        crate::account_profile_sync::sync_account_profiles(&db, &second).unwrap();

        assert_eq!(
            profile_facts(&db, "12345678900000")["email"].as_str(),
            Some("new-head@example.com"),
            "the head-office row carries the account's new value"
        );
        assert_eq!(
            profile_facts(&db, branch)["email"].as_str(),
            Some("new-head@example.com"),
            "the inheriting branch's cache moves with the head office"
        );
        let resolved = db.get_branch(branch).unwrap().unwrap();
        assert_eq!(
            resolved.facts[&crate::tax_profile::BranchField::Email].value,
            "new-head@example.com"
        );
        assert!(resolved.facts[&crate::tax_profile::BranchField::Email].inherited);
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "a cache refresh is not a local edit"
        );
    }

    /// A taxpayer-level save copies the taxpayer's name into every profile for
    /// legacy readers. Neither that copy nor the label supplied when the
    /// branch was created is a later branch edit, so no `registered_name` is
    /// pending until the branch edit itself changes the label.
    #[test]
    fn a_taxpayer_type_save_does_not_turn_a_copied_name_into_a_branch_rename() {
        let (db, branch) = inheriting_branch_db();
        let rows = head_and_branch_rows("Acme North Store", head_details(), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        db.update_taxpayer(
            "123456789",
            crate::tax_profile::TaxpayerUpdate {
                name: Some("Acme".into()),
                taxpayer_type: Some(crate::profile::TaxpayerType::Corporation),
                birth_date: None,
            },
        )
        .unwrap();
        assert_eq!(
            profile_facts(&db, branch)["full_name"].as_str(),
            Some("Acme"),
            "the legacy-facing copy is still written"
        );
        assert_eq!(
            crate::db::taxpayers::branch_settings_name_on(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("Acme North Store"),
            "the creation label remains the visible branch label"
        );
        assert_eq!(
            local_account_name(db.connection(), branch).unwrap(),
            None,
            "a creation label is not yet a branch rename request"
        );
        assert!(!local_rename_pending(db.connection(), branch).unwrap());

        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: Some("User Renamed Store".into()),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        assert_eq!(
            local_account_name(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("User Renamed Store"),
            "a later branch edit is the rename source"
        );
    }

    /// An account-side rename is adopted as the new baseline instead of being
    /// reverted, but the branch's existing local label is still local display
    /// data and is not overwritten.
    #[test]
    fn an_account_side_branch_rename_does_not_become_a_local_rename() {
        let (db, branch) = inheriting_branch_db();
        let first = head_and_branch_rows("Acme North Store", head_details(), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &first).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());

        let renamed = head_and_branch_rows("Account Renamed Store", head_details(), 4);
        crate::account_profile_sync::sync_account_profiles(&db, &renamed).unwrap();
        assert_eq!(
            crate::db::taxpayers::branch_settings_name_on(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("Acme North Store"),
            "the existing local label is preserved"
        );
        assert_eq!(
            memory_companions(db.connection(), branch)
                .unwrap()
                .0
                .as_deref(),
            Some("Account Renamed Store"),
            "the account-side rename is the agreed baseline"
        );
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the account-side rename must not be written back"
        );
        crate::account_profile_sync::sync_account_profiles(&db, &renamed).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the agreed baseline must stay stable on the next sync"
        );
    }

    /// A label typed when the branch was created is not by itself a request to
    /// rename the account row. Activation registers the taxpayer's name; only a
    /// label edit after that agreed starting point may become a registered rename.
    #[test]
    fn a_label_present_before_activation_is_not_a_registered_name_edit() {
        let (db, branch) = inheriting_branch_db();
        let rows = head_and_branch_rows("Acme", head_details(), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());

        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the pre-activation label must not be sent as the account's registered name"
        );
        assert_eq!(
            crate::db::taxpayers::branch_settings_name_on(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("Acme North Store"),
            "the local label itself is preserved"
        );
    }

    /// A label edit typed before activation is measured against no agreed
    /// account name yet. The first refresh adopts the account row as that
    /// baseline, so the second refresh must not send the old edit as a
    /// registered rename.
    #[test]
    fn a_label_edit_before_activation_is_not_sent_after_the_second_refresh() {
        let (db, branch) = inheriting_branch_db();
        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: Some("Cebu Store".into()),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        assert!(
            crate::db::taxpayers::branch_settings_name_edit_pending_on(db.connection(), branch)
                .unwrap(),
            "the edit is pending before activation"
        );
        let rows = head_and_branch_rows("Acme", head_details(), 3);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());

        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the pre-activation edit must not be sent as the account's registered name"
        );
        assert_eq!(
            crate::db::taxpayers::branch_settings_name_on(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("Cebu Store"),
            "the local label itself is preserved"
        );
    }

    /// A verified row cannot be renamed on the account, but its local label is
    /// still the person's own data. A refresh must not overwrite it with the
    /// account row's registered name.
    #[test]
    fn a_refresh_preserves_a_verified_branchs_local_label() {
        let (db, branch) = inheriting_branch_db();
        let approved_rows = |version: u64| {
            let mut rows = head_and_branch_rows("Acme North Store", head_details(), version);
            rows[1].status = bir_submit::TinStatus::Approved;
            rows
        };
        crate::account_profile_sync::sync_account_profiles(&db, &approved_rows(3)).unwrap();
        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: Some("Cebu Store".into()),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();

        crate::account_profile_sync::sync_account_profiles(&db, &approved_rows(4)).unwrap();
        assert_eq!(
            crate::db::taxpayers::branch_settings_name_on(db.connection(), branch)
                .unwrap()
                .as_deref(),
            Some("Cebu Store"),
            "the refresh must not erase the local label"
        );
        assert!(outbox_list(db.connection()).unwrap().is_empty());
    }

    /// The conflict half of a rename-only write: another device has moved the
    /// ZIP to version 2, while this device renamed at version 1. Merging the
    /// details must rebase and keep the rename row rather than delete it.
    #[test]
    fn a_version_conflict_rebases_and_keeps_a_rename_only_write() {
        let (db, branch) = inheriting_branch_db();
        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: Some("Original".into()),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        let first = head_and_branch_rows("Original", head_details(), 1);
        crate::account_profile_sync::sync_account_profiles(&db, &first).unwrap();
        db.update_branch(
            branch,
            crate::tax_profile::BranchUpdate {
                name: Some("Acme North Store".into()),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        assert!(enqueue_details_write(db.connection(), branch).unwrap());
        assert!(local_rename_pending(db.connection(), branch).unwrap());

        let mut conflict_details = head_details();
        conflict_details["zip_code"] = json!("2222");
        let second = head_and_branch_rows("Original", conflict_details, 2);
        crate::account_profile_sync::sync_account_profiles(&db, &second).unwrap();

        assert!(
            local_rename_pending(db.connection(), branch).unwrap(),
            "the rename survives the conflict merge"
        );
        let queued = outbox_list(db.connection()).unwrap();
        let row = queued
            .iter()
            .find(|(tin, _, _, _, _)| tin == branch)
            .expect("the rename-only write is still queued");
        assert_eq!(row.2, 2, "the write is rebased onto the server's version");
        assert_eq!(row.1.zip_code.as_deref(), Some("2222"));
    }

    /// First contact: the account's row carries no details yet, the device
    /// has typed values — they queue for the write, and nothing is pulled
    /// down over them.
    #[test]
    fn typed_values_before_the_account_has_details_queue_a_write() {
        let db = open();
        // The person types the profile first: an empty row read creates it.
        let empty = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            json!({}),
            0,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &empty).unwrap();
        assert!(outbox_list(db.connection()).unwrap().is_empty());
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1100"))],
        )
        .unwrap();
        // The next sync sees the same empty details: only the device changed.
        crate::account_profile_sync::sync_account_profiles(&db, &empty).unwrap();
        let queued = outbox_list(db.connection()).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].1.zip_code.as_deref(), Some("1100"));
        assert_eq!(queued[0].2, 0);
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("1100"),
            "the typed value stays"
        );
    }

    #[test]
    fn a_rename_only_edit_queues_and_survives_the_next_sync() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            json!({}),
            0,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        db.connection()
            .execute(
                "UPDATE profiles SET data_json = json_set(data_json, '$.full_name', 'Juan D. Cruz')
                 WHERE tin = '12345678900000'",
                [],
            )
            .unwrap();
        assert!(
            enqueue_details_write(db.connection(), "12345678900000").unwrap(),
            "the rename alone must queue the row"
        );
        assert_eq!(outbox_list(db.connection()).unwrap().len(), 1);
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["full_name"].as_str(),
            Some("Juan D. Cruz"),
            "the account's older name must not revert the pending rename"
        );
        assert_eq!(
            outbox_list(db.connection()).unwrap().len(),
            1,
            "the queued rename stays queued"
        );
    }

    /// A change made on another device replaces the locally untouched value.
    #[test]
    fn server_change_replaces_an_untouched_local_value() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let mut changed = full_details();
        changed["zip_code"] = json!("1600");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            changed,
            8,
        )];
        let report = crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(
            report.details_changed, 1,
            "the details merge changed this device, so the display must reload"
        );
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(facts["zip_code"].as_str(), Some("1600"));
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "converged: no write"
        );
    }

    /// Both changed differently: the account's value is kept, the dropped
    /// local value becomes a notice, and nothing writes back.
    #[test]
    fn both_changed_keeps_the_account_value_with_a_notice() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // The device edits its ZIP without a sync in between.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        let mut changed = full_details();
        changed["zip_code"] = json!("1600");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            changed,
            8,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("1600"),
            "the account's value is kept"
        );
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        let notice = memory.notice.expect("the merge leaves a notice");
        assert_eq!(notice["zip_code"]["dropped"].as_str(), Some("1111"));
        assert_eq!(notice["zip_code"]["kept"].as_str(), Some("1600"));
        assert!(outbox_list(db.connection()).unwrap().is_empty());
    }

    /// Only the device changed: the local value stays and goes up in the
    /// write payload.
    #[test]
    fn device_change_survives_the_sync_and_writes_up() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("phone", serde_json::Value::from("09179998888"))],
        )
        .unwrap();
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(facts["phone"].as_str(), Some("09179998888"));
        let queued = outbox_list(db.connection()).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].1.phone.as_deref(), Some("09179998888"));
        assert_eq!(queued[0].2, 7);
    }

    /// Line of business: the newest year that has one is the value, wherever
    /// the person is looking; the flat field is only the fallback.
    #[test]
    fn line_of_business_reads_the_newest_year_that_has_one() {
        let db = open();
        // Empty details: nothing is written back, the records stand alone.
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            json!({}),
            0,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let tin = "12345678900000";
        db.set_year_facts(
            tin,
            2024,
            &crate::tax_profile::YearFactsPatch::from_json(&json!({"line_of_business": "Trading"}))
                .unwrap(),
        )
        .unwrap();
        let values = local_details_values(db.connection(), tin).unwrap().unwrap();
        assert_eq!(
            values.line_of_business.as_deref(),
            Some("Trading"),
            "the year record wins over the flat field"
        );
        db.set_year_facts(
            tin,
            2026,
            &crate::tax_profile::YearFactsPatch::from_json(
                &json!({"line_of_business": "Services"}),
            )
            .unwrap(),
        )
        .unwrap();
        let values = local_details_values(db.connection(), tin).unwrap().unwrap();
        assert_eq!(
            values.line_of_business.as_deref(),
            Some("Services"),
            "the newest year that has one wins"
        );
    }

    /// The read rule's write-back: a server change lands in the newest year
    /// that has a line of business, and a year that has its own keeps it.
    #[test]
    fn server_line_of_business_lands_in_the_newest_year_only() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let tin = "12345678900000";
        db.set_year_facts(
            tin,
            2024,
            &crate::tax_profile::YearFactsPatch::from_json(&json!({"line_of_business": "Trading"}))
                .unwrap(),
        )
        .unwrap();
        db.set_year_facts(
            tin,
            2026,
            &crate::tax_profile::YearFactsPatch::from_json(
                &json!({"line_of_business": "Services"}),
            )
            .unwrap(),
        )
        .unwrap();
        // The sync runs so the memory agrees with the device state.
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        outbox_list(db.connection()).unwrap();
        // The account changes the line of business.
        let mut changed = full_details();
        changed["line_of_business"] = json!("Consulting");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            changed,
            8,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let facts2026 = db.year_facts(tin, 2026).unwrap().unwrap();
        assert_eq!(
            facts2026.line_of_business.as_deref(),
            Some("Consulting"),
            "the newest year takes the change"
        );
        let facts2024 = db.year_facts(tin, 2024).unwrap().unwrap();
        assert_eq!(
            facts2024.line_of_business.as_deref(),
            Some("Trading"),
            "a year with its own value keeps it"
        );
    }

    /// The type the account carries replaces the device's by the merge, and
    /// propagates to every row of the root.
    #[test]
    fn server_type_applies_to_the_taxpayer() {
        let db = open();
        let mut details = full_details();
        details["taxpayer_type"] = json!("corporation");
        details["birth_date"] = serde_json::Value::Null;
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "ABC Corp",
            details,
            3,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let (taxpayer_type, _) =
            crate::db::taxpayers::type_birth_on(db.connection(), "123456789").unwrap();
        assert_eq!(
            taxpayer_type,
            Some(crate::profile::TaxpayerType::Corporation)
        );
    }

    /// The enqueue verb path: an edit after the sync queues exactly one
    /// write, and a second edit collapses into it.
    #[test]
    fn enqueue_after_save_coalesces_and_skips_when_in_step() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let tin = "12345678900000";
        // In step: nothing to write.
        assert!(!enqueue_after_save(&db, tin).unwrap());
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            tin,
            &[("zip_code", serde_json::Value::from("1600"))],
        )
        .unwrap();
        assert!(enqueue_after_save(&db, tin).unwrap());
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            tin,
            &[("phone", serde_json::Value::from("09171112222"))],
        )
        .unwrap();
        assert!(enqueue_after_save(&db, tin).unwrap());
        let queued = outbox_list(db.connection()).unwrap();
        assert_eq!(queued.len(), 1, "repeated edits collapse into one write");
        assert_eq!(queued[0].1.zip_code.as_deref(), Some("1600"));
        assert_eq!(queued[0].1.phone.as_deref(), Some("09171112222"));
    }

    /// A list row without a details object was not read: the merge leaves
    /// memory and the profile exactly as they were, instead of measuring
    /// against an empty object it invented.
    #[test]
    fn a_row_without_details_changes_nothing() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        // The next list carries the row without its details object.
        let mut bare = row_with_details("123456789", "00000", "Juan Dela Cruz", json!({}), 7);
        bare.details = None;
        bare.details_version = None;
        bare.details_updated_at = None;
        crate::account_profile_sync::sync_account_profiles(&db, &[bare]).unwrap();
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("1111"),
            "the typed value is untouched"
        );
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .expect("the memory of the first read stays");
        assert_eq!(memory.version, 7, "no merge ran, the memory is unmoved");
        assert_eq!(memory.base.zip_code.as_deref(), Some("1100"));
    }

    /// A value the validator refuses can never go up: once its write carried
    /// the last agreed value, later syncs queue nothing, the version stands,
    /// and correcting the value is what sends it.
    #[test]
    fn a_refused_value_never_requeues() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // The device types a ZIP the account refuses, then syncs three times.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("12345"))],
        )
        .unwrap();
        for round in 1..=3 {
            crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
            assert!(
                outbox_list(db.connection()).unwrap().is_empty(),
                "sync {round} queues nothing for a value that stays refused"
            );
            let memory = memory_read(db.connection(), "12345678900000")
                .unwrap()
                .unwrap();
            assert_eq!(memory.version, 7, "sync {round} leaves the version");
        }
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("12345"),
            "the typed value stays on the device"
        );
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        let notice = memory.notice.expect("the refusal is marked");
        assert_eq!(notice["zip_code"]["kind"].as_str(), Some("refused"));
        // Correcting the value is a valid change, and valid changes go up.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let queued = outbox_list(db.connection()).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].1.zip_code.as_deref(), Some("1111"));
    }

    /// The account holds corporation; the device's type is the unconfirmed
    /// default; the base is corporation. Neither the sync nor a save may
    /// remove the account's type: an unconfirmed type is no local change.
    #[test]
    fn an_unconfirmed_type_never_removes_the_accounts_type() {
        let db = open();
        let mut details = full_details();
        details["taxpayer_type"] = json!("corporation");
        details["birth_date"] = serde_json::Value::Null;
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "ABC Corp",
            details,
            3,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // The device's type stands unconfirmed: the default nobody chose.
        db.connection()
            .execute(
                "UPDATE profiles SET data_json = json_set(data_json, '$.taxpayer_type_confirmed', 0) WHERE tin = '12345678900000'",
                [],
            )
            .unwrap();
        for _ in 0..2 {
            crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
            assert!(
                outbox_list(db.connection()).unwrap().is_empty(),
                "the sync queues nothing that would empty the account's type"
            );
        }
        assert!(
            !enqueue_after_save(&db, "12345678900000").unwrap(),
            "a save queues nothing either"
        );
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        assert_eq!(memory.base.taxpayer_type.as_deref(), Some("corporation"));
        let (taxpayer_type, _) =
            crate::db::taxpayers::type_birth_on(db.connection(), "123456789").unwrap();
        assert_eq!(
            taxpayer_type,
            Some(crate::profile::TaxpayerType::Corporation),
            "the device adopts the account's type"
        );
    }

    /// A TIN the account does not list queues nothing.
    #[test]
    fn a_tin_not_on_the_account_never_queues() {
        let db = open();
        crate::account_profile_sync::sync_account_profiles(&db, &[]).unwrap();
        assert!(!enqueue_after_save(&db, "12345678900000").unwrap());
        assert!(outbox_list(db.connection()).unwrap().is_empty());
    }
    /// One tap puts the device's dropped value back: the profile keys hold it
    /// again and the outbox carries a fresh write measured against the account's
    /// own base, so the next drain offers it to the account.
    #[test]
    fn applying_a_dropped_value_writes_it_back_and_requeues() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // Both sides moved: the device typed another ZIP, the account moved to a third.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        let mut moved = full_details();
        moved["zip_code"] = serde_json::Value::from("1600");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            moved,
            8,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // The merge kept the account's 1600 on the device and noticed the dropped 1111.
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(facts["zip_code"], serde_json::Value::from("1600"));
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        let notice = memory.notice.unwrap().to_string();
        assert!(
            notice.contains("\"merge\""),
            "the merge is noticed: {notice}"
        );
        assert!(
            apply_dropped_value(db.connection(), "12345678900000", "zip_code", "1111").unwrap()
        );
        // The verb's other half: the re-applied value is a fresh local change and queues its write.
        assert!(enqueue_after_save(&db, "12345678900000").unwrap());
        let facts = profile_facts(&db, "12345678900000");
        assert_eq!(
            facts["zip_code"],
            serde_json::Value::from("1111"),
            "the device's value is back"
        );
        let queued = outbox_list(db.connection()).unwrap();
        assert_eq!(queued.len(), 1, "the re-applied value queues a fresh write");
        assert_eq!(queued[0].1.zip_code.as_deref(), Some("1111"));
    }

    /// A change typed and then changed back while its write still waited
    /// sends nothing: offline 1100 -> 1111 -> 1100 leaves the outbox empty.
    #[test]
    fn a_shared_or_owned_elsewhere_row_queues_nothing() {
        let db = open();
        // The row starts as the account's own: memory exists and a typed
        // address queues.
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Shared Co",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[(
                "registered_address",
                serde_json::Value::from("45 Shared Lane"),
            )],
        )
        .unwrap();
        assert!(enqueue_after_save(&db, "12345678900000").unwrap());
        assert_eq!(outbox_list(db.connection()).unwrap().len(), 1);

        // The list then reports a live share on the row: memory and the
        // queued write go with it, and nothing typed there queues again.
        let mut row = row_with_details("123456789", "00000", "Shared Co", full_details(), 8);
        row.shared = Some(bir_submit::tins::SharedAccess {
            role: bir_submit::tins::ShareRole::File,
            since: None,
        });
        merge_rows_for_root(db.connection(), &[&row]).unwrap();
        assert!(
            memory_read(db.connection(), "12345678900000")
                .unwrap()
                .is_none()
        );
        assert!(outbox_list(db.connection()).unwrap().is_empty());
        assert!(!enqueue_after_save(&db, "12345678900000").unwrap());

        // A row another account owns approved behaves the same.
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Shared Co",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            memory_read(db.connection(), "12345678900000")
                .unwrap()
                .is_some()
        );
        let mut row = row_with_details("123456789", "00000", "Shared Co", full_details(), 8);
        row.owned_elsewhere = true;
        merge_rows_for_root(db.connection(), &[&row]).unwrap();
        assert!(
            memory_read(db.connection(), "12345678900000")
                .unwrap()
                .is_none()
        );
        assert!(!enqueue_after_save(&db, "12345678900000").unwrap());
    }

    #[test]
    fn a_value_changed_back_before_the_write_queues_nothing() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(
            memory_read(db.connection(), "12345678900000")
                .unwrap()
                .unwrap()
                .base
                .zip_code
                .as_deref(),
            Some("1100")
        );
        // Offline: type 1111, queue the write.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        assert!(enqueue_after_save(&db, "12345678900000").unwrap());
        assert_eq!(outbox_list(db.connection()).unwrap().len(), 1);
        // Still offline: change it back to what the account already has.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1100"))],
        )
        .unwrap();
        assert!(
            !enqueue_after_save(&db, "12345678900000").unwrap(),
            "no change against the base queues no write"
        );
        assert!(
            outbox_list(db.connection()).unwrap().is_empty(),
            "the middle value's queued write is gone: the drain sends nothing"
        );
    }

    /// A second both-changed merge of one field must not overwrite the first
    /// dropped value before it is seen.
    #[test]
    fn an_unseen_dropped_value_survives_a_second_merge() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // The device changes ZIP to 1111; the account moves to 1600.
        crate::db::taxpayers::write_profile_keys_pub(
            db.connection(),
            "12345678900000",
            &[("zip_code", serde_json::Value::from("1111"))],
        )
        .unwrap();
        let mut moved = full_details();
        moved["zip_code"] = json!("1600");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            moved,
            8,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        // Before the person acts, the account moves again; the device's value
        // is still the unwritten 1111 and the merge fires a second time.
        let mut moved = full_details();
        moved["zip_code"] = json!("1200");
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            moved,
            9,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        let memory = memory_read(db.connection(), "12345678900000")
            .unwrap()
            .unwrap();
        let notice = memory.notice.expect("a merge notice waits");
        assert_eq!(
            notice["zip_code"]["dropped"].as_str(),
            Some("1111"),
            "the first dropped value is kept until seen, not overwritten"
        );
    }

    /// A value that never parses as a type answers false and writes nothing.
    #[test]
    fn applying_an_unknown_type_writes_nothing() {
        let db = open();
        let rows = vec![row_with_details(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            full_details(),
            7,
        )];
        crate::account_profile_sync::sync_account_profiles(&db, &rows).unwrap();
        assert!(
            !apply_dropped_value(
                db.connection(),
                "12345678900000",
                "taxpayer_type",
                "not-a-type"
            )
            .unwrap()
        );
    }
}
