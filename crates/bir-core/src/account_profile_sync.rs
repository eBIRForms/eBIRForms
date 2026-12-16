//! Account tax-profile rows mapped into this device's local tax profiles.
//!
//! The network shape stays in `bir-submit::tins`; this module owns the local
//! conflict rule. S2's details are intentionally read through one mapper
//! (`details_of`) so the versioned details payload can become one more input
//! without changing the room-bound sync path.

use std::collections::{BTreeMap, BTreeSet};

use bir_submit::AccountTin;
use chrono::NaiveDate;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use crate::db::{Database, DbError};
use crate::profile::{TaxpayerProfile, TaxpayerType};
use crate::tax_profile::{
    BranchFacts, BranchField, BranchSettings, is_head_office_code, normalize_branch_code,
};

/// Details as S2 carries them. `None` means the server did not say the
/// field, so a first branch import can inherit it. An empty branch-fact
/// string is different: the account row names it as the branch's deliberate
/// blank override, and `facts_present` keeps that distinction after the text
/// lands in `BranchFacts`.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct DetailsMapping {
    taxpayer_type: Option<TaxpayerType>,
    birth_date: Option<NaiveDate>,
    line_of_business: Option<String>,
    facts: BranchFacts,
    /// Branch facts the account row names, including a deliberate blank.
    /// `BranchFacts` itself holds only text, so an empty string would
    /// otherwise look exactly like an omitted field.
    facts_present: BTreeSet<BranchField>,
}

/// The details mapper. Only fields the server actually carries become seed
/// values; omitted branch facts stay empty so the caller can mark them
/// inherited.
pub(crate) fn details_of(row: &AccountTin) -> DetailsMapping {
    let values = row
        .details
        .as_ref()
        .map(crate::account_details::values_from_json)
        .unwrap_or_default();
    let taxpayer_type = values
        .taxpayer_type
        .as_deref()
        .and_then(crate::account_details_sync::type_from_server);
    let birth_date = values
        .birth_date
        .as_deref()
        .and_then(|raw| NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok());
    let mut facts = BranchFacts::default();
    let mut facts_present = BTreeSet::new();
    for (field, value) in [
        (
            BranchField::RegisteredAddress,
            values.registered_address.clone(),
        ),
        (BranchField::ZipCode, values.zip_code.clone()),
        (BranchField::RdoCode, values.rdo_code.clone()),
        (BranchField::Phone, values.phone.clone()),
        (BranchField::Email, values.email.clone()),
    ] {
        if let Some(value) = value {
            facts_present.insert(field);
            facts.set(field, value);
        }
    }
    DetailsMapping {
        taxpayer_type,
        birth_date,
        line_of_business: values.line_of_business,
        facts,
        facts_present,
    }
}

/// What one server row can say about a local branch.
#[derive(Clone)]
struct ProfileSeed {
    registered_name: String,
    taxpayer_type: Option<TaxpayerType>,
    birth_date: Option<NaiveDate>,
    line_of_business: Option<String>,
    facts: BranchFacts,
    facts_present: BTreeSet<BranchField>,
    /// The row's Buwiz address exactly as the account gives it, or none.
    confirmation_email: Option<String>,
    /// The row's confirmation-copy state exactly as the account gives it, or none.
    copy: Option<bir_submit::TinCopy>,
}

fn row_lends_its_own_buwiz_address(row: &AccountTin) -> bool {
    row.confirmation_email
        .as_deref()
        .and_then(crate::profile::buwiz_lent_root)
        == Some(row.key.root())
}

fn seed_of(row: &AccountTin) -> Option<ProfileSeed> {
    let registered_name = row.registered_name.trim();
    if registered_name.is_empty() {
        return None;
    }
    let details = details_of(row);
    Some(ProfileSeed {
        registered_name: registered_name.to_owned(),
        taxpayer_type: details.taxpayer_type,
        birth_date: details.birth_date,
        line_of_business: details.line_of_business,
        facts: details.facts,
        facts_present: details.facts_present,
        confirmation_email: row.confirmation_email.clone(),
        copy: row.copy.clone(),
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountProfileSyncReport {
    pub taxpayers_created: usize,
    pub branches_created: usize,
    pub branches_renamed: usize,
    pub branches_type_confirmed: usize,
    pub branches_server_facts_changed: usize,
    /// Rows whose details merge wrote a changed value onto this device.
    pub details_changed: usize,
    pub branches_unchanged: usize,
    pub rows_skipped: usize,
}

fn profile_json(
    root: &str,
    branch_code: &str,
    seed: &ProfileSeed,
    taxpayer_type: &TaxpayerType,
    taxpayer_type_confirmed: bool,
) -> Result<String, DbError> {
    let profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
        "id": null,
        "full_name": seed.registered_name,
        "tin": {
            "segment1": &root[0..3],
            "segment2": &root[3..6],
            "segment3": &root[6..9],
            "branch": branch_code,
        },
        "rdo_code": seed.facts.rdo_code,
        "line_of_business": seed.line_of_business.clone().unwrap_or_default(),
        "registered_address": seed.facts.registered_address,
        "zip_code": seed.facts.zip_code,
        "phone": seed.facts.phone,
        "email": seed.facts.email,
        "confirmation_email": seed.confirmation_email,
        "copy": seed.copy,
        "default_form_type": "",
        "taxpayer_type": taxpayer_type,
        "birth_date": seed.birth_date,
    }))?;
    let mut value = serde_json::to_value(&profile)?;
    value["taxpayer_type_confirmed"] = Value::from(taxpayer_type_confirmed);
    Ok(serde_json::to_string(&value)?)
}

fn normalized_stored_code(tin: &str) -> Option<String> {
    match tin.get(9..) {
        // A legacy 9-digit profile key is the root itself: its head office.
        Some("") => Some("00000".to_owned()),
        Some(raw) => normalize_branch_code(raw).ok(),
        None => None,
    }
}

struct ServerTypeDecision {
    server_type: Option<TaxpayerType>,
    encoded_type: Option<Value>,
    apply: bool,
}

fn server_type_key(root: &str) -> String {
    format!("account_sync_server_taxpayer_type:{root}")
}

fn decide_server_type(
    conn: &rusqlite::Connection,
    root: &str,
    server_type: Option<&TaxpayerType>,
) -> Result<ServerTypeDecision, DbError> {
    let encoded_type = server_type.map(serde_json::to_value).transpose()?;
    let type_name = encoded_type
        .as_ref()
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    let apply = if let Some(type_name) = &type_name {
        let last: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [server_type_key(root)],
                |row| row.get(0),
            )
            .optional()?;
        let changed = last.as_deref() != Some(type_name.as_str());
        if changed {
            conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![server_type_key(root), type_name],
            )?;
        }
        changed
    } else {
        false
    };
    Ok(ServerTypeDecision {
        server_type: server_type.cloned(),
        encoded_type,
        apply,
    })
}

fn current_root_type(
    conn: &rusqlite::Connection,
    root: &str,
) -> Result<Option<(TaxpayerType, bool)>, DbError> {
    conn.query_row(
        "SELECT taxpayer_type, data_json FROM taxpayers WHERE tin_root = ?1",
        [root],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )
    .optional()?
    .map(|(raw_type, data_json)| {
        let taxpayer_type = serde_json::from_value(Value::String(raw_type)).unwrap_or_default();
        let confirmed = serde_json::from_str::<Value>(&data_json)
            .ok()
            .and_then(|data| data.get("taxpayer_type_confirmed").and_then(Value::as_bool))
            .unwrap_or(true);
        Ok((taxpayer_type, confirmed))
    })
    .transpose()
}

fn insert_branch(
    conn: &rusqlite::Connection,
    root: &str,
    branch: &str,
    seed: &ProfileSeed,
    type_decision: &ServerTypeDecision,
    root_type: Option<&(TaxpayerType, bool)>,
) -> Result<(), DbError> {
    let (taxpayer_type, taxpayer_type_confirmed) = if type_decision.apply {
        (
            type_decision
                .server_type
                .clone()
                .or_else(|| seed.taxpayer_type.clone())
                .unwrap_or_default(),
            true,
        )
    } else if let Some((taxpayer_type, confirmed)) = root_type {
        (taxpayer_type.clone(), *confirmed)
    } else {
        (
            seed.taxpayer_type.clone().unwrap_or_default(),
            seed.taxpayer_type.is_some(),
        )
    };
    // Values absent from the account row are not owned empty answers on a
    // device seeing the branch for the first time. They inherit the head
    // office, exactly as a locally created branch does; values the account
    // does carry remain the branch's own facts.
    let inherited: BTreeSet<BranchField> = if is_head_office_code(branch) {
        BTreeSet::new()
    } else {
        BranchField::ALL
            .into_iter()
            .filter(|field| !seed.facts_present.contains(field))
            .collect()
    };
    let branch_json = if inherited.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&BranchSettings {
            explicit_inherited: BTreeSet::new(),
            inherited,
            ..BranchSettings::default()
        })?)
    };
    conn.execute(
        "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
        params![
            format!("{root}{branch}"),
            profile_json(root, branch, seed, &taxpayer_type, taxpayer_type_confirmed)?,
            branch_json
        ],
    )?;
    Ok(())
}

/// Write the server rows' owned facts onto the branches of this root. The
/// root-level registered name belongs to the taxpayer and its head office;
/// every other branch keeps the registered name of its own server row. A
/// server taxpayer type wins only when the server's value changed since the
/// last one this device applied; otherwise a type the person chose here stays
/// untouched. Nothing else in `data_json` is touched: local-only details,
/// credentials, mail settings and form choices stay exactly as the user typed
/// them.
fn write_server_owned_facts(
    conn: &rusqlite::Connection,
    root: &str,
    registered_name: &str,
    branch_names: &BTreeMap<String, String>,
    branch_emails: &BTreeMap<String, Option<String>>,
    branch_copies: &BTreeMap<String, Option<bir_submit::TinCopy>>,
    type_decision: &ServerTypeDecision,
) -> Result<(usize, usize, usize, usize), DbError> {
    let rows: Vec<(String, String)> = conn
        .prepare(
            "SELECT tin, data_json FROM profiles
             WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1",
        )?
        .query_map([root], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut renamed = 0;
    let mut unchanged = 0;
    let mut type_confirmed = 0;
    let mut server_facts_changed = 0;
    let encoded_type = &type_decision.encoded_type;
    let apply_server_type = type_decision.apply;
    for (tin, data_json) in rows {
        let Ok(mut data) = serde_json::from_str::<Value>(&data_json) else {
            unchanged += 1;
            continue;
        };
        let Some(object) = data.as_object_mut() else {
            unchanged += 1;
            continue;
        };
        let mut changed = false;
        let mut facts_changed = false;
        let branch_code = normalized_stored_code(&tin);
        let server_name = if branch_code.as_deref().is_some_and(is_head_office_code) {
            Some(registered_name)
        } else {
            branch_code
                .as_deref()
                .and_then(|code| branch_names.get(code))
                .map(String::as_str)
        };
        let rename_pending = crate::account_details_sync::local_rename_pending(conn, &tin)?;
        if !rename_pending
            && let Some(server_name) = server_name
            && object.get("full_name").and_then(Value::as_str) != Some(server_name)
        {
            object.insert("full_name".into(), Value::from(server_name));
            renamed += 1;
            changed = true;
        }
        if apply_server_type && let Some(encoded_type) = encoded_type {
            let confirmed = Value::from(true);
            if object.get("taxpayer_type") != Some(encoded_type)
                || object.get("taxpayer_type_confirmed") != Some(&confirmed)
            {
                object.insert("taxpayer_type".into(), encoded_type.clone());
                object.insert("taxpayer_type_confirmed".into(), confirmed);
                type_confirmed += 1;
                changed = true;
            }
        }
        // The row's Buwiz address and confirmation-copy state, set or cleared
        // on this successful read exactly as the account gives them; rows of
        // branches the list does not carry keep what they have.
        if let Some(branch_code) = branch_code.as_deref()
            && let Some(email) = branch_emails.get(branch_code)
        {
            let written = object
                .get("confirmation_email")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if written.as_deref() != email.as_deref() {
                match email {
                    Some(email) => {
                        object.insert("confirmation_email".into(), Value::from(email.clone()))
                    }
                    None => object.remove("confirmation_email"),
                };
                changed = true;
                facts_changed = true;
            }
        }
        if let Some(branch_code) = branch_code.as_deref()
            && let Some(copy) = branch_copies.get(branch_code)
        {
            let desired = copy.as_ref().map(bir_submit::TinCopy::wire_json);
            let written = object.get("copy").filter(|value| !value.is_null());
            if written != desired.as_ref() {
                match desired {
                    Some(copy) => {
                        object.insert("copy".into(), copy);
                    }
                    None => {
                        object.remove("copy");
                    }
                }
                changed = true;
                facts_changed = true;
            }
        }
        if facts_changed {
            server_facts_changed += 1;
        }
        if changed {
            conn.execute(
                "UPDATE profiles SET data_json = ?2 WHERE tin = ?1",
                params![tin, serde_json::to_string(&data)?],
            )?;
        } else {
            unchanged += 1;
        }
    }
    conn.execute(
        "UPDATE taxpayers SET name = ?2, updated_at = datetime('now')
         WHERE tin_root = ?1 AND name <> ?2",
        params![root, registered_name],
    )?;
    if apply_server_type && let Some(encoded_type) = encoded_type {
        let type_name = encoded_type.as_str().unwrap_or_default().to_owned();
        conn.execute(
            "UPDATE taxpayers
             SET taxpayer_type = ?2,
                 data_json = json_set(data_json, '$.taxpayer_type_confirmed', json('true')),
                 updated_at = datetime('now')
             WHERE tin_root = ?1
               AND (taxpayer_type <> ?2
                    OR json_extract(data_json, '$.taxpayer_type_confirmed') IS NOT 1)",
            params![root, type_name],
        )?;
    }
    Ok((renamed, unchanged, type_confirmed, server_facts_changed))
}

/// Clear every account-lent confirmation address and copy state in this room.
/// Sign-out and an owner change use this before the room handle drops: those
/// facts belong to the account row that lent them, never to the taxpayer
/// profile itself. Editable drafts also lose only their email-box edit
/// provenance, so a lent address typed under this account can re-resolve;
/// every other typed profile box keeps its provenance. The profile and the
/// person's own email stay untouched. Returns how many stored profiles changed.
pub fn clear_lent_profile_facts(db: &Database) -> Result<usize, DbError> {
    let tx = db.conn.unchecked_transaction()?;
    let stored: Vec<(String, String)> = tx
        .prepare("SELECT tin, data_json FROM profiles")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut changed = 0;
    for (tin, data_json) in stored {
        let Ok(mut data) = serde_json::from_str::<Value>(&data_json) else {
            continue;
        };
        let Some(object) = data.as_object_mut() else {
            continue;
        };
        let email_removed = object.remove("confirmation_email").is_some();
        let copy_removed = object.remove("copy").is_some();
        if email_removed || copy_removed {
            tx.execute(
                "UPDATE profiles SET data_json = ?2 WHERE tin = ?1",
                params![tin, serde_json::to_string(&data)?],
            )?;
            changed += 1;
        }
    }
    crate::db::drafts::clear_email_profile_edit_provenance(&tx, None)?;
    tx.commit()?;
    Ok(changed)
}

/// Apply the account's `include=all` rows to this open room only. A row that
/// disappears from the server never deletes a local profile; a server row
/// that already exists locally updates only server-owned facts. Fields the
/// server does not carry yet (address, RDO, ZIP, phone, email and line of
/// business) are never overwritten. A root deleted on this device stays
/// deleted: sync skips it until the person creates that TIN again on this
/// device. One branch deleted on this device likewise stays deleted until
/// that branch is created here again. The TIN itself remains on the Buwiz
/// account.
pub fn sync_account_profiles(
    db: &Database,
    rows: &[AccountTin],
) -> Result<AccountProfileSyncReport, DbError> {
    let mut report = AccountProfileSyncReport::default();
    let mut by_root: BTreeMap<String, BTreeMap<String, &AccountTin>> = BTreeMap::new();
    let mut seeds = BTreeMap::new();
    for row in rows {
        let Some(seed) = seed_of(row) else {
            report.rows_skipped += 1;
            continue;
        };
        by_root
            .entry(row.key.root().to_owned())
            .or_default()
            .entry(format!("{}{}", row.key.root(), row.key.branch()))
            .or_insert(row);
        seeds.insert(format!("{}{}", row.key.root(), row.key.branch()), seed);
    }

    let tx = db.conn.unchecked_transaction()?;
    for (root, branches) in by_root {
        if crate::db::taxpayers::taxpayer_root_deleted(&tx, &root)? {
            report.rows_skipped += branches.len();
            continue;
        }
        let head_key = format!("{root}00000");
        let name_row = branches.get(&head_key).or_else(|| branches.values().next());
        let Some(name_row) = name_row else {
            continue;
        };
        let Some(name_seed) =
            seeds.get(&format!("{}{}", name_row.key.root(), name_row.key.branch()))
        else {
            continue;
        };
        let registered_name = name_seed.registered_name.clone();

        let before_taxpayers: i64 = tx.query_row(
            "SELECT COUNT(*) FROM taxpayers WHERE tin_root = ?1",
            [&root],
            |row| row.get(0),
        )?;
        let stored: Vec<String> = tx
            .prepare(
                "SELECT tin FROM profiles
                 WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1",
            )?
            .query_map([&root], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let existing: BTreeSet<String> = stored
            .iter()
            .filter_map(|tin| normalized_stored_code(tin))
            .collect();
        let server_type = branches.values().find_map(|row| {
            seeds
                .get(&format!("{}{}", row.key.root(), row.key.branch()))
                .and_then(|seed| seed.taxpayer_type.clone())
        });
        let type_decision = decide_server_type(&tx, &root, server_type.as_ref())?;
        let root_type = current_root_type(&tx, &root)?;

        for (full_tin, row) in &branches {
            let Some(seed) = seeds.get(full_tin) else {
                continue;
            };
            if crate::db::taxpayers::taxpayer_branch_deleted(&tx, &root, row.key.branch())? {
                report.rows_skipped += 1;
                continue;
            }
            if existing.contains(row.key.branch()) {
                report.branches_unchanged += 1;
                continue;
            }
            insert_branch(
                &tx,
                &root,
                row.key.branch(),
                seed,
                &type_decision,
                root_type.as_ref(),
            )?;
            report.branches_created += 1;
        }

        crate::db::taxpayers::sync_taxpayer_rows(&tx)?;
        let after_taxpayers: i64 = tx.query_row(
            "SELECT COUNT(*) FROM taxpayers WHERE tin_root = ?1",
            [&root],
            |row| row.get(0),
        )?;
        if before_taxpayers == 0 && after_taxpayers == 1 {
            report.taxpayers_created += 1;
        }
        let branch_names: BTreeMap<String, String> = branches
            .iter()
            .filter_map(|(full_tin, row)| {
                seeds
                    .get(full_tin)
                    .map(|seed| (row.key.branch().to_owned(), seed.registered_name.clone()))
            })
            .collect();
        let branch_emails: BTreeMap<String, Option<String>> = branches
            .values()
            .map(|row| (row.key.branch().to_owned(), row.confirmation_email.clone()))
            .collect();
        let branch_copies: BTreeMap<String, Option<bir_submit::TinCopy>> = branches
            .values()
            .map(|row| (row.key.branch().to_owned(), row.copy.clone()))
            .collect();
        let (renamed, _, type_confirmed, server_facts_changed) = write_server_owned_facts(
            &tx,
            &root,
            &registered_name,
            &branch_names,
            &branch_emails,
            &branch_copies,
            &type_decision,
        )?;
        report.branches_renamed += renamed;
        report.branches_type_confirmed += type_confirmed;
        report.branches_server_facts_changed += server_facts_changed;

        // A8: the details of every row merge three-way against what this
        // device last agreed with the account; a write the merge cannot
        // settle queues itself in the outbox. Profiles this sync just
        // created carry the server's values already, so they merge clean
        // and never queue a write.
        let branch_rows: Vec<&AccountTin> = branches.values().copied().collect();
        report.details_changed +=
            crate::account_details_sync::merge_rows_for_root(&tx, &branch_rows)?;
    }

    // `include=all` is the complete list for the signed-in account. A live
    // shared TIN is part of it through the grantee account's own row, as
    // mock_account's `shares_carry_the_owners_address_only_on_a_live_file_grant_of_an_approved_row`
    // proves, so this sweep is already scoped to what the signed-in account
    // carries. A stored profile whose key the read does not carry lost its
    // lent Buwiz address and its copy state with the row: the TIN was removed,
    // revoked or contested away, or its share ended. A carried row can lose
    // the same lent address without disappearing — a file share re-roled to
    // view is the case — so provenance retires whenever the current row no
    // longer lends that address, while the row-owned facts themselves were
    // already written exactly by the per-root loop. Clear the facts of a row
    // that is gone, and retire only email-box provenance in either loss path
    // so a typed lent address can re-resolve. The profile itself, the person's
    // own email and every other typed box's provenance stay exactly as they
    // are. Keys are built exactly as the per-root loop builds them, so a
    // carried legacy key the loop wrote is never stripped here; only rows the
    // seed accepts count as carried, so a row the loop skips cannot keep stale
    // facts either. A failed or cached read never reaches here.
    let carried: BTreeSet<String> = rows
        .iter()
        .filter(|row| seed_of(row).is_some())
        .map(|row| format!("{}{}", row.key.root(), row.key.branch()))
        .collect();
    let lending: BTreeSet<String> = rows
        .iter()
        .filter(|row| seed_of(row).is_some() && row_lends_its_own_buwiz_address(row))
        .map(|row| format!("{}{}", row.key.root(), row.key.branch()))
        .collect();
    let stored: Vec<(String, String)> = tx
        .prepare("SELECT tin, data_json FROM profiles WHERE length(tin) >= 9")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (tin, data_json) in stored {
        let (Some(root), Some(branch)) = (tin.get(..9), normalized_stored_code(&tin)) else {
            continue;
        };
        let key = format!("{root}{branch}");
        let row_carried = carried.contains(&key);
        if row_carried && lending.contains(&key) {
            continue;
        }
        crate::db::drafts::clear_email_profile_edit_provenance(&tx, Some(&tin))?;
        if row_carried {
            continue;
        }
        let Ok(mut data) = serde_json::from_str::<Value>(&data_json) else {
            continue;
        };
        let Some(object) = data.as_object_mut() else {
            continue;
        };
        let email_removed = object.remove("confirmation_email").is_some();
        let copy_removed = object.remove("copy").is_some();
        if email_removed || copy_removed {
            tx.execute(
                "UPDATE profiles SET data_json = ?2 WHERE tin = ?1",
                params![tin, serde_json::to_string(&data)?],
            )?;
            report.branches_server_facts_changed += 1;
        }
    }
    tx.commit()?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_submit::TinKey;

    fn row(root: &str, branch: &str, name: &str) -> AccountTin {
        AccountTin {
            id: String::new(),
            key: TinKey::parse(&format!("{root}{branch}")).unwrap(),
            registered_name: name.to_owned(),
            status: bir_submit::TinStatus::Approved,
            can_send: true,
            next: bir_submit::Next::Send,
            message: None,
            test_only: false,
            reasons: Vec::new(),
            note: None,
            action_url: None,
            owned_elsewhere: false,
            access_request: None,
            shared: None,
            details: None,
            details_version: None,
            details_updated_at: None,
            confirmation_email: None,
            copy: None,
        }
    }

    fn row_with_email(
        root: &str,
        branch: &str,
        name: &str,
        confirmation_email: Option<&str>,
    ) -> AccountTin {
        let mut row = row(root, branch, name);
        row.confirmation_email = confirmation_email.map(str::to_owned);
        row
    }

    fn insert_draft_with_profile_edits(db: &Database, tin: &str) {
        let lent = format!("{}@buwiz.com", &tin[..9]);
        let data = serde_json::json!({
            "tin": tin,
            "email_address": lent,
            "profile_edits": ["txtEmail", "frm1601c:txtRDOCode"]
        });
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, status, data_json)
                 VALUES (?1, '1601C', 2026, 3, 'Draft', ?2)",
                params![tin, serde_json::to_string(&data).unwrap()],
            )
            .unwrap();
    }

    fn stored_profile_edits(db: &Database, tin: &str) -> Vec<String> {
        let data_json: String = db
            .conn
            .query_row(
                "SELECT data_json FROM form_drafts WHERE tin = ?1",
                [tin],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<Value>(&data_json).unwrap()["profile_edits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key.as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn a_new_device_recreates_inheritance_for_branch_details_the_account_does_not_carry() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut head = row("123456789", "00000", "Acme");
        head.details = Some(serde_json::json!({
            "registered_address": "1 Head Street",
            "email": "head@example.com"
        }));
        head.details_version = Some(3);
        let mut branch = row("123456789", "00001", "Acme Branch");
        branch.details = Some(serde_json::json!({
            "email": "branch@example.com"
        }));
        branch.details_version = Some(3);

        sync_account_profiles(&db, &[head, branch]).unwrap();

        let imported = db.get_branch("12345678900001").unwrap().unwrap();
        assert_eq!(
            imported.value(crate::tax_profile::BranchField::RegisteredAddress),
            "1 Head Street"
        );
        assert_eq!(
            imported.value(crate::tax_profile::BranchField::Email),
            "branch@example.com",
            "a value the account does carry stays the branch's own"
        );
        assert!(
            imported.facts[&crate::tax_profile::BranchField::RegisteredAddress].inherited,
            "the missing account value is represented as inheritance, not an owned empty value"
        );
        assert!(
            !imported.facts[&crate::tax_profile::BranchField::Email].inherited,
            "the carried account value is not marked inherited"
        );
        assert!(
            crate::account_details::outbox_list(db.connection())
                .unwrap()
                .is_empty(),
            "inherited values are not queued back as branch edits"
        );
    }

    /// The fresh-import probe: the head-office account row carries the
    /// taxpayer's birth date and the branch row omits it. Even though the
    /// taxpayer row is seeded from the head office before the branch merge,
    /// the merge still copies the canonical date into the branch's flat
    /// profile copy, which return forms read.
    #[test]
    fn fresh_import_copies_head_office_birth_date_to_branch_profiles() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut head = row("123456789", "00000", "Juan Dela Cruz");
        head.details = Some(serde_json::json!({
            "taxpayer_type": "individual",
            "birth_date": "1990-01-15"
        }));
        head.details_version = Some(3);
        let mut branch = row("123456789", "00001", "Juan Branch");
        branch.details = Some(serde_json::json!({}));
        branch.details_version = Some(3);

        sync_account_profiles(&db, &[head, branch]).unwrap();

        let (_, taxpayer_birth) =
            crate::db::taxpayers::type_birth_on(db.connection(), "123456789").unwrap();
        assert_eq!(
            taxpayer_birth,
            Some(chrono::NaiveDate::from_ymd_opt(1990, 1, 15).unwrap())
        );
        let imported = db.get_profile("12345678900001").unwrap().unwrap();
        assert_eq!(
            imported.birth_date,
            Some(chrono::NaiveDate::from_ymd_opt(1990, 1, 15).unwrap()),
            "the branch copy forms read must carry the canonical date"
        );
    }

    /// The blank-cache probe: a fresh import whose head-office row carries
    /// the ZIP while the branch row omits it marks the branch fact inherited.
    /// The merge writes nothing for an inherited key the account omits, so
    /// without the refresh the raw profile cache — what the safety-copy
    /// export reads — would stay blank even though resolution shows 1100.
    #[test]
    fn fresh_import_populates_inherited_branch_caches_without_a_head_office_update() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut head = row("123456789", "00000", "Acme");
        head.details = Some(serde_json::json!({
            "zip_code": "1100",
            "email": "head@example.com"
        }));
        head.details_version = Some(3);
        let mut branch = row("123456789", "00001", "Acme Branch");
        branch.details = Some(serde_json::json!({}));
        branch.details_version = Some(3);

        sync_account_profiles(&db, &[head, branch]).unwrap();

        let raw: String = db
            .connection()
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '12345678900001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let facts: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            facts["zip_code"].as_str(),
            Some("1100"),
            "the inherited cache holds the head office's value, not a blank"
        );
        assert_eq!(facts["email"].as_str(), Some("head@example.com"));
        let imported = db.get_branch("12345678900001").unwrap().unwrap();
        assert!(
            imported.facts[&crate::tax_profile::BranchField::ZipCode].inherited,
            "the fact stays inherited; only its cache is populated"
        );
    }

    #[test]
    fn the_rows_buwiz_address_is_written_and_cleared_with_the_read() {
        let db = Database::open_in_memory_for_tests().unwrap();
        // A successful read that carries the address writes it onto the branch's profile.
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        )];
        sync_account_profiles(&db, &rows).unwrap();
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(
            profile.confirmation_email.as_deref(),
            Some("123456789@buwiz.com")
        );
        assert_eq!(profile.confirmation_email(), "123456789@buwiz.com");
        // The account stopping to return it clears it; the profile's own email stays.
        let rows = vec![row("123456789", "00000", "Juan Dela Cruz")];
        sync_account_profiles(&db, &rows).unwrap();
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
        assert_eq!(profile.confirmation_email(), profile.email);
    }

    #[test]
    fn a_row_the_list_stops_carrying_loses_its_address_and_copy_and_the_persons_email_is_never_touched()
     {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut maria = row_with_email(
            "223456789",
            "00000",
            "Maria Santos",
            Some("223456789@buwiz.com"),
        );
        maria.copy = Some(bir_submit::TinCopy::On {
            hint: "m***@example.com".to_owned(),
        });
        let rows = vec![
            row_with_email(
                "123456789",
                "00000",
                "Juan Dela Cruz",
                Some("123456789@buwiz.com"),
            ),
            maria,
        ];
        sync_account_profiles(&db, &rows).unwrap();
        // Give the dropped profile its own typed email before the read that
        // drops its row: the profile and the email survive the clear.
        db.conn
            .execute(
                "UPDATE profiles SET data_json = json_set(data_json, '$.email', 'maria@example.test') WHERE tin = '22345678900000'",
                [],
            )
            .unwrap();
        insert_draft_with_profile_edits(&db, "22345678900000");
        insert_draft_with_profile_edits(&db, "12345678900000");
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        )];
        let report = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(report.branches_server_facts_changed, 1);
        assert_eq!(
            stored_profile_edits(&db, "22345678900000"),
            ["frm1601c:txtRDOCode"]
        );
        assert_eq!(
            stored_profile_edits(&db, "12345678900000"),
            ["txtEmail", "frm1601c:txtRDOCode"],
            "a carried row keeps all of its typed-box provenance"
        );
        let dropped = db.get_profile("22345678900000").unwrap().unwrap();
        assert_eq!(dropped.confirmation_email, None);
        assert_eq!(dropped.copy, None, "the copy state clears with the row");
        assert_eq!(dropped.email, "maria@example.test");
        assert_eq!(dropped.full_name, "Maria Santos");
        let kept = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(
            kept.confirmation_email.as_deref(),
            Some("123456789@buwiz.com")
        );
    }

    #[test]
    fn a_carried_row_that_stops_lending_retires_its_lent_email_provenance() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        )];
        sync_account_profiles(&db, &rows).unwrap();
        insert_draft_with_profile_edits(&db, "12345678900000");

        // The same row stays carried — a file share re-roled to view does —
        // but it no longer lends its address. Only that own-lent email
        // provenance retires; the row itself is not treated as lost.
        let rows = vec![row("123456789", "00000", "Juan Dela Cruz")];
        sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(
            stored_profile_edits(&db, "12345678900000"),
            ["frm1601c:txtRDOCode"]
        );
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
    }

    #[test]
    fn clearing_every_lent_fact_keeps_the_profile_and_the_persons_own_email() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut row = row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        );
        row.copy = Some(bir_submit::TinCopy::On {
            hint: "r***@example.com".to_owned(),
        });
        sync_account_profiles(&db, &[row]).unwrap();
        db.conn
            .execute(
                "UPDATE profiles SET data_json = json_set(data_json, '$.email', 'juan@example.test') WHERE tin = '12345678900000'",
                [],
            )
            .unwrap();
        insert_draft_with_profile_edits(&db, "12345678900000");

        assert_eq!(clear_lent_profile_facts(&db).unwrap(), 1);
        assert_eq!(
            stored_profile_edits(&db, "12345678900000"),
            ["frm1601c:txtRDOCode"]
        );
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
        assert_eq!(profile.copy, None);
        assert_eq!(profile.email, "juan@example.test");
        assert_eq!(profile.full_name, "Juan Dela Cruz");
        assert_eq!(clear_lent_profile_facts(&db).unwrap(), 0);
    }

    #[test]
    fn an_approved_row_that_disappears_clears_the_address_and_the_next_draft_takes_the_own_email() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        )];
        sync_account_profiles(&db, &rows).unwrap();
        db.conn
            .execute(
                "UPDATE profiles SET data_json = json_set(data_json, '$.email', 'juan@example.test') WHERE tin = '12345678900000'",
                [],
            )
            .unwrap();
        // The next successful read carries nothing: the TIN was removed.
        let report = sync_account_profiles(&db, &[]).unwrap();
        assert_eq!(report.branches_server_facts_changed, 1);
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
        // The draft's lent address re-resolves to the profile's own email.
        assert_eq!(
            profile.reresolve_confirmation_email("123456789@buwiz.com", false),
            "juan@example.test"
        );
    }

    #[test]
    fn a_carried_legacy_key_holds_its_facts_and_a_second_read_changes_nothing() {
        let db = Database::open_in_memory_for_tests().unwrap();
        // A profile stored under a legacy 12-digit key (branch 000, not
        // zero-padded) is the carried head office as much as the 14-digit one.
        let mut row = row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        );
        row.copy = Some(bir_submit::TinCopy::Off);
        sync_account_profiles(&db, std::slice::from_ref(&row)).unwrap();
        db.conn
            .execute(
                "UPDATE profiles SET tin = '123456789000' WHERE tin = '12345678900000'",
                [],
            )
            .unwrap();
        sync_account_profiles(&db, std::slice::from_ref(&row)).unwrap();
        let profile = db.get_profile("123456789000").unwrap().unwrap();
        assert_eq!(
            profile.confirmation_email.as_deref(),
            Some("123456789@buwiz.com"),
            "the address the loop wrote must survive the sweep"
        );
        assert_eq!(profile.copy, Some(bir_submit::TinCopy::Off));
        let second = sync_account_profiles(&db, &[row]).unwrap();
        assert_eq!(
            second.branches_server_facts_changed, 0,
            "an identical second read changes nothing"
        );
    }

    #[test]
    fn a_carried_row_the_seed_skips_loses_its_stored_facts() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "Juan Dela Cruz",
            Some("123456789@buwiz.com"),
        )];
        sync_account_profiles(&db, &rows).unwrap();
        // The next read carries the same row, but with an empty registered
        // name: the seed skips it, the per-root loop never applies it, and
        // its stale facts must not survive.
        let rows = vec![row_with_email(
            "123456789",
            "00000",
            "",
            Some("123456789@buwiz.com"),
        )];
        let report = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(report.rows_skipped, 1);
        assert_eq!(report.branches_server_facts_changed, 1);
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
    }

    #[test]
    fn the_rows_copy_state_is_written_changed_and_cleared_with_the_read() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut first = row("123456789", "00000", "Juan Dela Cruz");
        first.copy = Some(bir_submit::TinCopy::On {
            hint: "r***@example.com".to_owned(),
        });
        let first_report = sync_account_profiles(&db, &[first]).unwrap();
        assert_eq!(first_report.branches_server_facts_changed, 0);
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(
            profile.copy,
            Some(bir_submit::TinCopy::On {
                hint: "r***@example.com".to_owned()
            })
        );
        let branch = db.get_branch("12345678900000").unwrap().unwrap();
        assert_eq!(branch.copy, profile.copy);

        let mut waiting = row("123456789", "00000", "Juan Dela Cruz");
        waiting.copy = Some(bir_submit::TinCopy::Waiting {
            hint: "n***@example.com".to_owned(),
            effective_at: 1796947200,
            current_hint: Some("r***@example.com".to_owned()),
        });
        let waiting_report = sync_account_profiles(&db, &[waiting]).unwrap();
        assert_eq!(waiting_report.branches_server_facts_changed, 1);
        assert_eq!(
            db.get_profile("12345678900000").unwrap().unwrap().copy,
            Some(bir_submit::TinCopy::Waiting {
                hint: "n***@example.com".to_owned(),
                effective_at: 1796947200,
                current_hint: Some("r***@example.com".to_owned())
            })
        );

        let cleared_report =
            sync_account_profiles(&db, &[row("123456789", "00000", "Juan Dela Cruz")]).unwrap();
        assert_eq!(cleared_report.branches_server_facts_changed, 1);
        assert_eq!(
            db.get_profile("12345678900000").unwrap().unwrap().copy,
            None
        );
    }

    #[test]
    fn fresh_sync_creates_two_exact_profiles_and_is_idempotent() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![
            row("123456789", "00000", "Juan Dela Cruz"),
            row("223456789", "00000", "Maria Santos"),
        ];
        let first = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(first.taxpayers_created, 2);
        assert_eq!(first.branches_created, 2);
        assert_eq!(db.list_taxpayers().unwrap().len(), 2);
        let second = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(second.branches_created, 0);
        assert_eq!(db.list_taxpayers().unwrap().len(), 2);
    }

    #[test]
    fn server_name_updates_but_user_typed_details_win() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123456789".into(),
            name: "Typed Name".into(),
            taxpayer_type: TaxpayerType::Corporation,
            birth_date: None,
            head_office: BranchFacts {
                rdo_code: "039".into(),
                registered_address: "Typed address".into(),
                zip_code: "1100".into(),
                phone: "09170000000".into(),
                email: "typed@example.test".into(),
            },
        })
        .unwrap();
        let rows = vec![row("123456789", "00000", "Server Name")];
        sync_account_profiles(&db, &rows).unwrap();
        let branch = db.get_branch("12345678900000").unwrap().unwrap();
        assert_eq!(branch.name, "Head office");
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.full_name, "Server Name");
        assert_eq!(profile.registered_address, "Typed address");
        assert_eq!(profile.rdo_code, "039");
        assert_eq!(profile.email, "typed@example.test");
        assert_eq!(profile.taxpayer_type, TaxpayerType::Corporation);
    }

    #[test]
    fn branches_keep_their_own_server_names_and_a_second_pull_renames_nothing() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![
            row("123456789", "00000", "Head Office Name"),
            row("123456789", "00001", "Branch Office Name"),
            row("123456789", "00002", "Second Branch Name"),
        ];
        sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(
            db.get_profile("12345678900000").unwrap().unwrap().full_name,
            "Head Office Name"
        );
        assert_eq!(
            db.get_profile("12345678900001").unwrap().unwrap().full_name,
            "Branch Office Name"
        );
        assert_eq!(
            db.get_profile("12345678900002").unwrap().unwrap().full_name,
            "Second Branch Name"
        );

        let second = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(second.branches_renamed, 0);
        assert_eq!(
            db.get_profile("12345678900001").unwrap().unwrap().full_name,
            "Branch Office Name"
        );
        assert_eq!(
            db.get_profile("12345678900002").unwrap().unwrap().full_name,
            "Second Branch Name"
        );
    }

    #[test]
    fn a_legacy_root_profile_is_the_head_office_for_server_facts() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.conn
            .execute(
                "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                params!["123456789", r#"{"full_name":"Legacy Name"}"#],
            )
            .unwrap();

        let report =
            sync_account_profiles(&db, &[row("123456789", "00000", "Server Name")]).unwrap();
        assert_eq!(report.branches_created, 0);
        assert_eq!(report.branches_renamed, 1);
        let stored: String = db
            .conn
            .query_row(
                "SELECT json_extract(data_json, '$.full_name') FROM profiles WHERE tin = '123456789'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, "Server Name");
        let suffixed: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM profiles WHERE tin = '12345678900000'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            suffixed, 0,
            "the legacy head row is renamed in place, not duplicated under a suffix"
        );
    }

    #[test]
    fn missing_server_rows_never_delete_local_profiles() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123456789".into(),
            name: "Local Only".into(),
            taxpayer_type: TaxpayerType::Individual,
            birth_date: None,
            head_office: BranchFacts::default(),
        })
        .unwrap();
        sync_account_profiles(&db, &[]).unwrap();
        assert!(db.get_branch("12345678900000").unwrap().is_some());
    }

    #[test]
    fn a_branch_only_server_row_creates_no_extra_head_office() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![row("123456789", "00002", "Branch Taxpayer")];
        sync_account_profiles(&db, &rows).unwrap();
        let taxpayer = db.get_taxpayer("123456789").unwrap().unwrap();
        assert_eq!(taxpayer.branches.len(), 1);
        assert_eq!(taxpayer.branches[0].branch_code, "00002");
        assert!(db.get_branch("12345678900000").unwrap().is_none());
    }

    #[test]
    fn details_mapper_maps_the_servers_six_lowercase_types() {
        for (raw, expected) in [
            ("individual", TaxpayerType::Individual),
            ("corporation", TaxpayerType::Corporation),
            ("partnership", TaxpayerType::Partnership),
            ("cooperative", TaxpayerType::Cooperative),
            ("estate", TaxpayerType::Estate),
            ("trust", TaxpayerType::Trust),
        ] {
            let mut parsed = row("123456789", "00000", "Juan Dela Cruz");
            parsed.details = Some(serde_json::json!({"taxpayer_type": raw}));
            assert_eq!(details_of(&parsed).taxpayer_type, Some(expected));
        }
    }

    #[test]
    fn a_corporation_details_row_arrives_as_a_confirmed_corporation() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut corp = row("123456789", "00000", "Server Corp");
        corp.details = Some(serde_json::json!({"taxpayer_type": "corporation"}));
        sync_account_profiles(&db, &[corp]).unwrap();
        let taxpayer = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert_eq!(taxpayer.taxpayer_type, TaxpayerType::Corporation);
        assert!(taxpayer.taxpayer_type_confirmed);
        let profile = db.get_profile("12345678900000").unwrap().unwrap();
        assert_eq!(profile.taxpayer_type, TaxpayerType::Corporation);
    }

    #[test]
    fn a_row_without_a_type_stays_unconfirmed_until_the_person_chooses_one() {
        let db = Database::open_in_memory_for_tests().unwrap();
        sync_account_profiles(&db, &[row("123456789", "00000", "Server Name")]).unwrap();
        let taxpayer = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert!(!taxpayer.taxpayer_type_confirmed);
        let raw: String = db
            .conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '12345678900000'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap()["taxpayer_type_confirmed"],
            Value::from(false)
        );

        db.update_taxpayer(
            "123456789",
            crate::tax_profile::TaxpayerUpdate {
                taxpayer_type: Some(TaxpayerType::Partnership),
                ..Default::default()
            },
        )
        .unwrap();
        let chosen = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert_eq!(chosen.taxpayer_type, TaxpayerType::Partnership);
        assert!(chosen.taxpayer_type_confirmed);
    }

    #[test]
    fn a_stored_profile_that_is_not_a_json_object_is_skipped() {
        let db = Database::open_in_memory_for_tests().unwrap();
        for (tin, raw) in [("12345678900000", "[]"), ("12345678900001", "42")] {
            db.conn
                .execute(
                    "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                    params![tin, raw],
                )
                .unwrap();
        }
        sync_account_profiles(&db, &[row("123456789", "00000", "Server Name")]).unwrap();
        assert_eq!(
            db.conn
                .query_row(
                    "SELECT data_json FROM profiles WHERE tin = '12345678900000'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "[]"
        );
    }

    #[test]
    fn a_root_deleted_on_this_device_stays_deleted_until_created_here_again() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut corp = row("123456789", "00000", "Server Corp");
        corp.details = Some(serde_json::json!({"taxpayer_type": "corporation"}));
        sync_account_profiles(&db, &[corp.clone()]).unwrap();
        db.delete_taxpayer("123456789").unwrap();

        let skipped = sync_account_profiles(&db, &[corp.clone()]).unwrap();
        assert_eq!(skipped.rows_skipped, 1);
        assert!(db.get_taxpayer("123456789").unwrap().is_none());

        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123456789".into(),
            name: "Typed Again".into(),
            taxpayer_type: TaxpayerType::Individual,
            birth_date: None,
            head_office: BranchFacts::default(),
        })
        .unwrap();
        sync_account_profiles(&db, &[corp]).unwrap();
        let synced = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert_eq!(synced.name, "Server Corp");
        // The server type did not change since this device last applied it,
        // so the type chosen while creating the TIN again stays local-owned.
        assert_eq!(synced.taxpayer_type, TaxpayerType::Individual);
        assert!(synced.taxpayer_type_confirmed);
    }

    #[test]
    fn a_branch_deleted_on_this_device_stays_deleted_until_created_here_again() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![
            row("123456789", "00000", "Server Corp"),
            row("123456789", "00001", "Server Corp"),
        ];
        sync_account_profiles(&db, &rows).unwrap();
        db.delete_profile("12345678900001").unwrap();

        let skipped = sync_account_profiles(&db, &rows).unwrap();
        assert_eq!(skipped.rows_skipped, 1);
        assert!(db.get_branch("12345678900001").unwrap().is_none());
        assert!(
            crate::db::taxpayers::taxpayer_branch_deleted(&db.conn, "123456789", "00001").unwrap()
        );

        db.create_branch(
            "123456789",
            crate::tax_profile::NewBranch {
                branch_code: "00001".into(),
                name: "Chosen again".into(),
                fields: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        assert!(
            !crate::db::taxpayers::taxpayer_branch_deleted(&db.conn, "123456789", "00001").unwrap()
        );
        sync_account_profiles(&db, &rows).unwrap();
        assert!(db.get_branch("12345678900001").unwrap().is_some());
    }

    #[test]
    fn a_type_chosen_here_wins_until_the_servers_type_itself_changes() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut corp = row("123456789", "00000", "Server Corp");
        corp.details = Some(serde_json::json!({"taxpayer_type": "corporation"}));
        sync_account_profiles(&db, std::slice::from_ref(&corp)).unwrap();

        db.update_taxpayer(
            "123456789",
            crate::tax_profile::TaxpayerUpdate {
                taxpayer_type: Some(TaxpayerType::Partnership),
                ..Default::default()
            },
        )
        .unwrap();
        sync_account_profiles(&db, std::slice::from_ref(&corp)).unwrap();
        let kept = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert_eq!(kept.taxpayer_type, TaxpayerType::Partnership);
        assert!(kept.taxpayer_type_confirmed);

        let mut changed = row("123456789", "00000", "Server Corp");
        changed.details = Some(serde_json::json!({"taxpayer_type": "estate"}));
        sync_account_profiles(&db, &[changed]).unwrap();
        let updated = db.get_taxpayer("123456789").unwrap().unwrap().taxpayer;
        assert_eq!(updated.taxpayer_type, TaxpayerType::Estate);
        assert!(updated.taxpayer_type_confirmed);
    }

    #[test]
    fn a_synced_branch_follows_the_roots_chosen_type_when_the_server_type_is_not_applied() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut corp = row("123456789", "00000", "Server Corp");
        corp.details = Some(serde_json::json!({"taxpayer_type": "corporation"}));
        sync_account_profiles(&db, std::slice::from_ref(&corp)).unwrap();
        db.update_taxpayer(
            "123456789",
            crate::tax_profile::TaxpayerUpdate {
                taxpayer_type: Some(TaxpayerType::Partnership),
                ..Default::default()
            },
        )
        .unwrap();
        sync_account_profiles(&db, std::slice::from_ref(&corp)).unwrap();

        let mut branch = row("123456789", "00001", "Server Corp");
        branch.details = Some(serde_json::json!({"taxpayer_type": "corporation"}));
        sync_account_profiles(&db, &[corp, branch]).unwrap();

        let profile = db.get_profile("12345678900001").unwrap().unwrap();
        assert_eq!(profile.taxpayer_type, TaxpayerType::Partnership);
        let raw: String = db
            .conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '12345678900001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap()["taxpayer_type_confirmed"],
            Value::from(true)
        );
    }

    #[test]
    fn creating_a_taxpayer_again_clears_every_branch_tombstone_under_it() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let rows = vec![
            row("123456789", "00000", "Server Corp"),
            row("123456789", "00001", "Server Corp"),
        ];
        sync_account_profiles(&db, &rows).unwrap();
        db.delete_profile("12345678900001").unwrap();
        assert!(
            crate::db::taxpayers::taxpayer_branch_deleted(&db.conn, "123456789", "00001").unwrap()
        );
        db.delete_taxpayer("123456789").unwrap();

        db.create_taxpayer(crate::tax_profile::NewTaxpayer {
            tin_root: "123456789".into(),
            name: "Chosen Again".into(),
            taxpayer_type: TaxpayerType::Individual,
            birth_date: None,
            head_office: BranchFacts::default(),
        })
        .unwrap();
        assert!(
            !crate::db::taxpayers::taxpayer_branch_deleted(&db.conn, "123456789", "00001").unwrap()
        );

        sync_account_profiles(&db, &rows).unwrap();
        assert!(db.get_branch("12345678900001").unwrap().is_some());
    }

    #[test]
    fn tin_key_normalizes_legacy_branches_for_server_comparison() {
        let key = TinKey::parse("123456789001").unwrap();
        assert_eq!(key.branch(), "00001");
    }
}
