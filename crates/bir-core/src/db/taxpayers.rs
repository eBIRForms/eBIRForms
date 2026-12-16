//! Taxpayers, branches, yearly forms, form templates and prefill resolution
//! (tax-profile redesign Phase 1). Domain types and rules live in
//! [`crate::tax_profile`].
//!
//! A branch is a `profiles` row. Its own facts stay in `profiles.data_json`
//! (so legacy readers keep working); inherited fields hold a cached copy of
//! the head office's value that is refreshed whenever the head office or the
//! taxpayer changes. Readers of this module always resolve inheritance from
//! the head office's current value instead of trusting the cache.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::{Database, DbError};
use crate::forms::FilingStatus;
use crate::forms::agent::carry;
use crate::forms::forms_set::{FormSetEntry, FormSetSource, PerYearFormsSet};
use crate::forms::registry::canonical_form_code;
use crate::profile::{IncomeTaxElection, TaxElectionHistory, TaxpayerProfile, TaxpayerType};
use crate::tax_profile::templates::{
    migrate_fields, snapshot_answers, template_form, updated_fields,
};
use crate::tax_profile::{AddedTaxYear, check_tax_year, format_tin_root};
use crate::tax_profile::{
    BranchFacts, BranchField, BranchName, BranchSettings, BranchUpdate, FieldSetting, FormTemplate,
    GroupingReview, NewBranch, NewTaxpayer, ResolvedBranch, TaxProfileError, Taxpayer,
    TaxpayerData, TaxpayerUpdate, TaxpayerWithBranches, TemplateField, TemplateSource,
    default_branch_name, is_head_office_code, normalize_branch_code, parse_tin_root, resolve_facts,
    validate_template_fields,
};
use crate::tax_profile::{
    EffectiveYearFacts, FactOwner, TaxTypeChip, TaxpayerCredentials, YearFacts, YearFactsPatch,
    YearFactsView, reject_reserved_tin_root,
};

type Result<T> = std::result::Result<T, TaxProfileError>;

/// Reason recorded on a yearly-form entry the user removed from the list.
const REMOVED_FROM_YEARLY_LIST: &str = "Removed from the yearly form list";

const DELETED_TAXPAYER_ROOT_PREFIX: &str = "deleted_taxpayer_root:";
const DELETED_TAXPAYER_BRANCH_PREFIX: &str = "deleted_taxpayer_branch:";

fn deleted_taxpayer_root_key(root: &str) -> String {
    format!("{DELETED_TAXPAYER_ROOT_PREFIX}{root}")
}

fn deleted_taxpayer_branch_key(root: &str, branch: &str) -> String {
    format!("{DELETED_TAXPAYER_BRANCH_PREFIX}{root}:{branch}")
}

/// Whether this device deliberately deleted `root`. Account sync must never
/// recreate such a root; only a taxpayer created again on this device clears
/// this record.
pub(crate) fn taxpayer_root_deleted(
    conn: &Connection,
    root: &str,
) -> std::result::Result<bool, DbError> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM settings WHERE key = ?1",
            [deleted_taxpayer_root_key(root)],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Whether this device deliberately deleted one branch of `root`. Account
/// sync must never recreate that branch; only creating the branch again on
/// this device clears this record.
pub(crate) fn taxpayer_branch_deleted(
    conn: &Connection,
    root: &str,
    branch: &str,
) -> std::result::Result<bool, DbError> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM settings WHERE key = ?1",
            [deleted_taxpayer_branch_key(root, branch)],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Record a branch deleted on this device. `delete_taxpayer` deletes branch
/// rows itself and records the covering root instead. A TIN whose suffix is
/// not a branch code records nothing rather than refusing the delete.
pub(crate) fn record_deleted_taxpayer_branch(
    conn: &Connection,
    tin: &str,
) -> std::result::Result<(), DbError> {
    let Some(root) = tin.get(..9) else {
        return Ok(());
    };
    let Some(raw_branch) = tin.get(9..) else {
        return Ok(());
    };
    let Ok(branch) = normalize_branch_code(raw_branch) else {
        return Ok(());
    };
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, '1')",
        [deleted_taxpayer_branch_key(root, &branch)],
    )?;
    Ok(())
}

/// Clear the device-local deletion record when a branch is created here again.
fn clear_deleted_taxpayer_branch(
    conn: &Connection,
    root: &str,
    branch: &str,
) -> std::result::Result<(), DbError> {
    conn.execute(
        "DELETE FROM settings WHERE key = ?1",
        [deleted_taxpayer_branch_key(root, branch)],
    )?;
    Ok(())
}

/// Clear a branch deletion record from a full TIN when that TIN is created
/// here again. Like the deletion write, an unusable suffix is not an error.
pub(crate) fn clear_deleted_taxpayer_branch_for_tin(
    conn: &Connection,
    tin: &str,
) -> std::result::Result<(), DbError> {
    let Some(root) = tin.get(..9) else {
        return Ok(());
    };
    let Some(raw_branch) = tin.get(9..) else {
        return Ok(());
    };
    let Ok(branch) = normalize_branch_code(raw_branch) else {
        return Ok(());
    };
    clear_deleted_taxpayer_branch(conn, root, &branch)
}

/// Creating a taxpayer again on purpose retires every branch-deletion record
/// under its root; the root's own recreation is the deliberate local choice.
fn clear_deleted_taxpayer_branches(
    conn: &Connection,
    root: &str,
) -> std::result::Result<(), DbError> {
    conn.execute(
        "DELETE FROM settings WHERE key LIKE ?1",
        [format!("{DELETED_TAXPAYER_BRANCH_PREFIX}{root}:%")],
    )?;
    Ok(())
}

/// D16 conflict policy: the target branch already has a template for the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateConflictPolicy {
    Replace,
    Skip,
}

/// D16 missing-form policy: the target branch does not file the form that year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingFormPolicy {
    AddForm,
    Skip,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkCopyReport {
    pub copied: Vec<String>,
    pub replaced: Vec<String>,
    pub skipped_existing: Vec<String>,
    pub skipped_missing_form: Vec<String>,
    /// Forms added to the target's yearly list under `AddForm`.
    pub forms_added: Vec<String>,
}

// =========================================================================
// Grouping (v20 migration and every-startup repair)
// =========================================================================

struct GroupedProfile {
    id: i64,
    tin: String,
    data: Value,
}

fn str_field<'a>(data: &'a Value, key: &str) -> &'a str {
    data.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn comparable_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Insert one `taxpayers` row per 9-digit root that has profiles but no row,
/// and drop rows whose root has no profile left. Existing rows never change,
/// so the D11 review is recorded exactly once, when the root is first grouped.
pub(crate) fn sync_taxpayer_rows(conn: &Connection) -> std::result::Result<(), DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, tin, data_json FROM profiles
         WHERE length(tin) >= 9
           AND substr(tin, 1, 9) NOT GLOB '*[^0-9]*'
           AND substr(tin, 1, 9) NOT IN (SELECT tin_root FROM taxpayers)
         ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut by_root: BTreeMap<String, Vec<GroupedProfile>> = BTreeMap::new();
    for row in rows {
        let (id, tin, json) = row?;
        // Lenient on purpose: a row written by a newer build must still be
        // grouped, and only top-level strings are read.
        let data = serde_json::from_str(&json).unwrap_or(Value::Null);
        by_root
            .entry(tin[..9].to_string())
            .or_default()
            .push(GroupedProfile { id, tin, data });
    }
    drop(stmt);

    for (root, profiles) in by_root {
        let zero_branch: Vec<&GroupedProfile> = profiles
            .iter()
            .filter(|profile| is_head_office_code(&profile.tin[9..]))
            .collect();
        let source = zero_branch.first().copied().unwrap_or(&profiles[0]);

        let distinct_names: BTreeSet<String> = profiles
            .iter()
            .map(|profile| comparable_name(str_field(&profile.data, "full_name")))
            .collect();
        let review = GroupingReview {
            differing_names: if distinct_names.len() > 1 {
                profiles
                    .iter()
                    .map(|profile| BranchName {
                        tin: profile.tin.clone(),
                        name: str_field(&profile.data, "full_name").to_string(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            missing_head_office: zero_branch.is_empty(),
            head_office_candidates: if zero_branch.len() > 1 {
                zero_branch
                    .iter()
                    .map(|profile| profile.tin.clone())
                    .collect()
            } else {
                Vec::new()
            },
            resolved_at: None,
        };
        let data = TaxpayerData {
            birth_date: source
                .data
                .get("birth_date")
                .and_then(|value| serde_json::from_value(value.clone()).ok())
                .flatten(),
            grouping_review: review.needs_review().then_some(review),
            taxpayer_type_confirmed: source
                .data
                .get("taxpayer_type_confirmed")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        };
        let taxpayer_type = match str_field(&source.data, "taxpayer_type") {
            "" => "Individual",
            stored => stored,
        };
        conn.execute(
            "INSERT INTO taxpayers (tin_root, name, taxpayer_type, data_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                root,
                str_field(&source.data, "full_name"),
                taxpayer_type,
                serde_json::to_string(&data)?
            ],
        )?;
        tracing::info!(
            tin_root = %crate::logging::tin_for_log(&root),
            branches = profiles.len(),
            source_profile_id = source.id,
            "Grouped existing profiles under one taxpayer"
        );
    }

    conn.execute(
        "DELETE FROM taxpayers
         WHERE tin_root NOT IN (SELECT substr(tin, 1, 9) FROM profiles)",
        [],
    )?;
    Ok(())
}

// =========================================================================
// Row helpers
// =========================================================================

struct BranchRow {
    id: i64,
    tin: String,
    data: Value,
    settings: BranchSettings,
}

impl BranchRow {
    fn code(&self) -> String {
        normalize_branch_code(&self.tin[9..]).unwrap_or_else(|_| self.tin[9..].to_string())
    }

    fn own_facts(&self) -> BranchFacts {
        let mut facts = BranchFacts::default();
        for field in BranchField::ALL {
            facts.set(field, str_field(&self.data, profile_key(field)).to_string());
        }
        facts
    }
}

/// The `TaxpayerProfile` JSON key each branch fact is stored under.
fn profile_key(field: BranchField) -> &'static str {
    match field {
        BranchField::RdoCode => "rdo_code",
        BranchField::RegisteredAddress => "registered_address",
        BranchField::ZipCode => "zip_code",
        BranchField::Phone => "phone",
        BranchField::Email => "email",
    }
}

fn branch_field_for_profile_key(key: &str) -> Option<BranchField> {
    match key {
        "rdo_code" => Some(BranchField::RdoCode),
        "registered_address" => Some(BranchField::RegisteredAddress),
        "zip_code" => Some(BranchField::ZipCode),
        "phone" => Some(BranchField::Phone),
        "email" => Some(BranchField::Email),
        _ => None,
    }
}

fn parse_branch_row(
    id: i64,
    tin: String,
    data_json: String,
    branch_json: Option<String>,
) -> Result<BranchRow> {
    let data = serde_json::from_str(&data_json).unwrap_or(Value::Null);
    let settings = branch_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    Ok(BranchRow {
        id,
        tin,
        data,
        settings,
    })
}

fn load_branch_rows(conn: &Connection, root: &str) -> Result<Vec<BranchRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, tin, data_json, branch_json FROM profiles
         WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1
         ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([root], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    let mut branches = Vec::new();
    for row in rows {
        let (id, tin, data_json, branch_json) = row?;
        branches.push(parse_branch_row(id, tin, data_json, branch_json)?);
    }
    Ok(branches)
}

/// Head office = the lowest-id zero-branch profile (D11 records duplicates).
fn head_office(rows: &[BranchRow]) -> Option<&BranchRow> {
    rows.iter().find(|row| is_head_office_code(&row.tin[9..]))
}

fn resolve_branch(row: &BranchRow, head: Option<&BranchRow>) -> ResolvedBranch {
    let is_head_office = head.is_some_and(|head| head.id == row.id);
    let head_facts = head.filter(|_| !is_head_office).map(BranchRow::own_facts);
    let code = row.code();
    ResolvedBranch {
        tin: row.tin.clone(),
        tin_root: row.tin[..9].to_string(),
        name: row
            .settings
            .name
            .clone()
            .unwrap_or_else(|| default_branch_name(&code)),
        branch_code: code,
        is_head_office,
        facts: resolve_facts(
            &row.own_facts(),
            &row.settings.inherited,
            head_facts.as_ref(),
        ),
        confirmation_email: row
            .data
            .get("confirmation_email")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|address| !address.is_empty())
            .map(str::to_owned),
        copy: row
            .data
            .get("copy")
            .and_then(bir_submit::TinCopy::parse_wire),
    }
}

fn resolve_all(rows: &[BranchRow]) -> Vec<ResolvedBranch> {
    let head = head_office(rows);
    let mut branches: Vec<ResolvedBranch> =
        rows.iter().map(|row| resolve_branch(row, head)).collect();
    branches.sort_by(|a, b| {
        b.is_head_office
            .cmp(&a.is_head_office)
            .then_with(|| a.branch_code.cmp(&b.branch_code))
            .then_with(|| a.tin.cmp(&b.tin))
    });
    branches
}

fn parse_taxpayer_type(raw: &str) -> TaxpayerType {
    serde_json::from_value(Value::String(raw.to_string())).unwrap_or_else(|_| {
        tracing::warn!(
            taxpayer_type = raw,
            "Unknown taxpayer type; using the default"
        );
        TaxpayerType::default()
    })
}

fn taxpayer_type_str(taxpayer_type: &TaxpayerType) -> Result<String> {
    match serde_json::to_value(taxpayer_type)? {
        Value::String(value) => Ok(value),
        other => Err(TaxProfileError::Invalid(format!(
            "Unexpected taxpayer type encoding {other}"
        ))),
    }
}

fn load_taxpayer(conn: &Connection, root: &str) -> Result<Option<Taxpayer>> {
    conn.query_row(
        "SELECT tin_root, name, taxpayer_type, data_json, created_at, updated_at
         FROM taxpayers WHERE tin_root = ?1",
        [root],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        },
    )
    .optional()?
    .map(
        |(tin_root, name, taxpayer_type, data_json, created_at, updated_at)| {
            let data: TaxpayerData = serde_json::from_str(&data_json)?;
            let archived = conn.query_row(
                "SELECT COUNT(*) > 0
                        AND COALESCE(SUM(CASE WHEN json_valid(data_json)
                                AND json_extract(data_json, '$.is_archived') = 1
                            THEN 0 ELSE 1 END), 0) = 0
                 FROM profiles WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1",
                [&tin_root],
                |row| row.get::<_, bool>(0),
            )?;
            Ok(Taxpayer {
                tin_root,
                name,
                taxpayer_type: parse_taxpayer_type(&taxpayer_type),
                taxpayer_type_confirmed: data.taxpayer_type_confirmed,
                birth_date: data.birth_date,
                grouping_review: data.grouping_review,
                created_at,
                updated_at,
                archived,
            })
        },
    )
    .transpose()
}

fn load_taxpayer_data(conn: &Connection, root: &str) -> Result<TaxpayerData> {
    let json: String = conn.query_row(
        "SELECT data_json FROM taxpayers WHERE tin_root = ?1",
        [root],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&json)?)
}

/// Set top-level keys of a stored profile without touching any other key, so
/// profile versions and settings this module does not own are preserved.
fn write_profile_keys(conn: &Connection, tin: &str, updates: &[(&str, Value)]) -> Result<()> {
    let json: String = conn.query_row(
        "SELECT data_json FROM profiles WHERE tin = ?1",
        [tin],
        |row| row.get(0),
    )?;
    let mut data: Value = serde_json::from_str(&json)?;
    let Some(object) = data.as_object_mut() else {
        return Err(TaxProfileError::Invalid(format!(
            "Profile {tin} is not a JSON object"
        )));
    };
    let mut changed = false;
    for (key, value) in updates {
        if object.get(*key) != Some(value) {
            object.insert((*key).to_string(), value.clone());
            changed = true;
        }
    }
    if changed {
        conn.execute(
            "UPDATE profiles SET data_json = ?1 WHERE tin = ?2",
            params![serde_json::to_string(&data)?, tin],
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Account details sync (#1247) helpers. The merge lives in
// crate::account_details_sync; these are the reads and writes of the
// local values it compares, kept beside the rows they touch.
// ---------------------------------------------------------------------

/// The branch facts as the person sees them, inheritance resolved: what the
/// account row for this branch must carry so every device shows the same.
pub(crate) fn resolved_facts_on(conn: &Connection, tin: &str) -> Result<Option<BranchFacts>> {
    let Some(root) = tin.get(..9) else {
        return Ok(None);
    };
    let rows = load_branch_rows(conn, root)?;
    let head = head_office(&rows);
    let Some(row) = rows.iter().find(|row| row.tin == tin) else {
        return Ok(None);
    };
    let resolved = resolve_branch(row, head);
    let mut facts = BranchFacts::default();
    for field in BranchField::ALL {
        facts.set(field, resolved.value(field).to_string());
    }
    Ok(Some(facts))
}

/// [`write_profile_keys`] for the details-merge write-back.
pub(crate) fn write_profile_keys_pub(
    conn: &Connection,
    tin: &str,
    updates: &[(&str, Value)],
) -> Result<()> {
    write_profile_keys(conn, tin, updates)
}

/// Write branch facts as the branch's own answers. Any updated inheritable
/// key leaves the inherited set in the same row write, so an account-carried
/// override cannot be applied to `data_json` while the branch still inherits
/// that key from the head office.
pub(crate) fn write_owned_profile_keys_pub(
    conn: &Connection,
    tin: &str,
    updates: &[(&str, Value)],
) -> Result<()> {
    let (json, branch_json): (String, Option<String>) = conn.query_row(
        "SELECT data_json, branch_json FROM profiles WHERE tin = ?1",
        [tin],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut data: Value = serde_json::from_str(&json)?;
    let Some(object) = data.as_object_mut() else {
        return Err(TaxProfileError::Invalid(format!(
            "Profile {tin} is not a JSON object"
        )));
    };
    let mut data_changed = false;
    for (key, value) in updates {
        if object.get(*key) != Some(value) {
            object.insert((*key).to_string(), value.clone());
            data_changed = true;
        }
    }

    let mut settings: BranchSettings = branch_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let mut settings_changed = false;
    for (key, _) in updates {
        if let Some(field) = branch_field_for_profile_key(key) {
            settings_changed |= settings.inherited.remove(&field);
            settings_changed |= settings.explicit_inherited.remove(&field);
        }
    }
    if data_changed || settings_changed {
        let branch_value = if settings == BranchSettings::default() {
            None
        } else {
            Some(serde_json::to_string(&settings)?)
        };
        conn.execute(
            "UPDATE profiles SET data_json = ?2, branch_json = ?3 WHERE tin = ?1",
            params![tin, serde_json::to_string(&data)?, branch_value],
        )?;
    }
    Ok(())
}

/// Mark branch facts as inherited without a person choosing Inherit:
/// inferred inheritance. The visible cache takes the head office's current
/// value, exactly as a typed Inherit would write it. The details merge uses
/// this when the account carries no value for the key: absent on the account
/// is inheritance, never an owned blank.
pub(crate) fn write_inherited_profile_keys_pub(
    conn: &Connection,
    tin: &str,
    keys: &[&str],
) -> Result<()> {
    let Some(root) = tin.get(..9) else {
        return Ok(());
    };
    let rows = load_branch_rows(conn, root)?;
    let head_facts = head_office(&rows).map(|head| head.own_facts());
    let mut settings = load_branch_settings(conn, tin)?;
    let mut updates = Vec::new();
    for key in keys {
        let Some(field) = branch_field_for_profile_key(key) else {
            continue;
        };
        settings.inherited.insert(field);
        let value = head_facts
            .as_ref()
            .map(|facts| facts.get(field).to_string())
            .unwrap_or_default();
        updates.push((*key, Value::from(value)));
    }
    if updates.is_empty() {
        return Ok(());
    }
    write_profile_keys(conn, tin, &updates)?;
    let branch_value = if settings == BranchSettings::default() {
        None
    } else {
        Some(serde_json::to_string(&settings)?)
    };
    conn.execute(
        "UPDATE profiles SET branch_json = ?2 WHERE tin = ?1",
        params![tin, branch_value],
    )?;
    Ok(())
}

/// [`refresh_inherited_caches`] for the details merge: an account-driven
/// write onto a head-office row must reach every inheriting branch's cache,
/// or the branch's `data_json` keeps the stale value the safety copy exports.
pub(crate) fn refresh_inherited_caches_pub(conn: &Connection, root: &str) -> Result<()> {
    refresh_inherited_caches(conn, root)
}

/// The taxpayer's type and birth date as the details fields carry them.
pub(crate) fn type_birth_on(
    conn: &Connection,
    root: &str,
) -> Result<(Option<TaxpayerType>, Option<chrono::NaiveDate>)> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT taxpayer_type, data_json FROM taxpayers WHERE tin_root = ?1",
            [root],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((raw_type, data_json)) = row else {
        return Ok((None, None));
    };
    let taxpayer_type = serde_json::from_value::<TaxpayerType>(Value::String(raw_type)).ok();
    let birth_date = serde_json::from_str::<Value>(&data_json)
        .ok()
        .and_then(|data| {
            data.get("birth_date")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .and_then(|raw| chrono::NaiveDate::parse_from_str(&raw, "%Y-%m-%d").ok());
    Ok((taxpayer_type, birth_date))
}

/// Write a merged type and birth date onto the taxpayer row and propagate
/// them to every branch profile of the root, exactly as a typed edit does.
/// `None` type leaves the type untouched (the device never holds no type);
/// `None` birth clears the birth date, which is what the merge means by it.
pub(crate) fn write_type_birth_on(
    conn: &Connection,
    root: &str,
    taxpayer_type: Option<&TaxpayerType>,
    birth_date: Option<chrono::NaiveDate>,
) -> Result<()> {
    let Some(mut taxpayer) = load_taxpayer(conn, root)? else {
        return Ok(());
    };
    if let Some(taxpayer_type) = taxpayer_type {
        taxpayer.taxpayer_type = taxpayer_type.clone();
        taxpayer.taxpayer_type_confirmed = true;
    }
    taxpayer.birth_date = birth_date;
    let mut data = load_taxpayer_data(conn, root)?;
    data.birth_date = taxpayer.birth_date;
    data.taxpayer_type_confirmed = taxpayer.taxpayer_type_confirmed;
    conn.execute(
        "UPDATE taxpayers
         SET taxpayer_type = ?2, data_json = ?3, updated_at = datetime('now')
         WHERE tin_root = ?1",
        params![
            root,
            taxpayer_type_str(&taxpayer.taxpayer_type)?,
            serde_json::to_string(&data)?
        ],
    )?;
    let updates = [
        (
            "taxpayer_type",
            serde_json::to_value(&taxpayer.taxpayer_type)?,
        ),
        ("birth_date", serde_json::to_value(taxpayer.birth_date)?),
        (
            "taxpayer_type_confirmed",
            Value::from(taxpayer.taxpayer_type_confirmed),
        ),
    ];
    for row in load_branch_rows(conn, root)? {
        write_profile_keys(conn, &row.tin, &updates)?;
    }
    Ok(())
}

/// Write the line of business the account and the device agreed on, by the
/// account's rule: a value goes to the newest year that has one, and the
/// current calendar year when none does. Clearing is different: every year
/// that still carries one must clear, or an older year becomes effective
/// again and the device sends the cleared value back.
pub(crate) fn write_account_line_of_business_on(
    conn: &Connection,
    tin: &str,
    value: Option<&str>,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT taxable_year, facts_json FROM year_facts WHERE tin = ?1 ORDER BY taxable_year DESC",
    )?;
    let rows: Vec<(u16, String)> = stmt
        .query_map([tin], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<std::result::Result<Vec<(u16, String)>, rusqlite::Error>>()?;
    let has_line = |raw: &str| {
        serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|facts| {
                facts
                    .get("line_of_business")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .is_some_and(|lob| !lob.trim().is_empty())
    };
    if value.is_none() {
        for (year, _) in rows.iter().filter(|(_, raw)| has_line(raw)) {
            let year = *year;
            let mut facts = ensure_year_facts(conn, tin, year)?;
            facts.line_of_business = None;
            write_year_facts(conn, tin, year, &facts)?;
        }
        return Ok(());
    }
    let target = rows
        .iter()
        .find(|(_, raw)| has_line(raw))
        .map(|(year, _)| *year);
    use chrono::Datelike as _;
    let year = target.unwrap_or_else(|| chrono::Utc::now().date_naive().year() as u16);
    let mut facts = ensure_year_facts(conn, tin, year)?;
    facts.line_of_business = value.map(str::to_owned);
    write_year_facts(conn, tin, year, &facts)?;
    Ok(())
}

/// Refresh the cached value of every inherited field under `root`.
fn refresh_inherited_caches(conn: &Connection, root: &str) -> Result<()> {
    let rows = load_branch_rows(conn, root)?;
    let Some(head) = head_office(&rows) else {
        return Ok(());
    };
    let head_facts = head.own_facts();
    for row in rows.iter().filter(|row| row.id != head.id) {
        let updates: Vec<(&str, Value)> = row
            .settings
            .inherited
            .iter()
            .map(|field| (profile_key(*field), Value::from(head_facts.get(*field))))
            .collect();
        if !updates.is_empty() {
            write_profile_keys(conn, &row.tin, &updates)?;
        }
    }
    Ok(())
}

fn new_profile_json(
    taxpayer: &Taxpayer,
    root: &str,
    branch_code: &str,
    facts: &BranchFacts,
) -> Result<String> {
    let profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
        "id": null,
        "full_name": taxpayer.name,
        "tin": {
            "segment1": &root[0..3],
            "segment2": &root[3..6],
            "segment3": &root[6..9],
            "branch": branch_code,
        },
        "rdo_code": facts.rdo_code,
        "line_of_business": "",
        "registered_address": facts.registered_address,
        "zip_code": facts.zip_code,
        "phone": facts.phone,
        "email": facts.email,
        "default_form_type": "",
        "taxpayer_type": taxpayer.taxpayer_type,
        "birth_date": taxpayer.birth_date,
    }))?;
    let mut value = serde_json::to_value(&profile)?;
    value["taxpayer_type_confirmed"] = Value::from(taxpayer.taxpayer_type_confirmed);
    Ok(serde_json::to_string(&value)?)
}

fn branch_exists(conn: &Connection, tin: &str) -> Result<()> {
    let exists = conn
        .query_row("SELECT 1 FROM profiles WHERE tin = ?1", [tin], |_| Ok(()))
        .optional()?
        .is_some();
    if exists {
        Ok(())
    } else {
        Err(TaxProfileError::NotFound(format!(
            "No branch with TIN {tin}"
        )))
    }
}

fn root_of(tin: &str) -> Result<String> {
    tin.get(..9)
        .ok_or_else(|| TaxProfileError::Invalid(format!("`{tin}` is not a full TIN")))
        .and_then(parse_tin_root)
}

fn non_empty(value: &str, what: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(TaxProfileError::Invalid(format!("{what} cannot be empty")))
    } else {
        Ok(trimmed.to_string())
    }
}

struct TemplateRow {
    id: i64,
    tin: String,
    form_code: String,
    fields_json: String,
    source: String,
    created_at: String,
    updated_at: String,
}

impl TemplateRow {
    fn into_template(self) -> Result<FormTemplate> {
        let fields = migrate_fields(&self.form_code, serde_json::from_str(&self.fields_json)?);
        Ok(FormTemplate {
            id: self.id,
            tin: self.tin,
            form_code: self.form_code,
            fields,
            source: TemplateSource::from_db(&self.source)?,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

fn query_template(conn: &Connection, tin: &str, form_code: &str) -> Result<Option<FormTemplate>> {
    conn.query_row(
        "SELECT id, tin, form_code, fields_json, source, created_at, updated_at
         FROM form_templates WHERE tin = ?1 AND form_code = ?2",
        params![tin, form_code],
        |row| {
            Ok(TemplateRow {
                id: row.get(0)?,
                tin: row.get(1)?,
                form_code: row.get(2)?,
                fields_json: row.get(3)?,
                source: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        },
    )
    .optional()?
    .map(TemplateRow::into_template)
    .transpose()
}

fn insert_template(
    conn: &Connection,
    tin: &str,
    form_code: &str,
    fields: &BTreeMap<String, TemplateField>,
    source: &TemplateSource,
) -> Result<()> {
    let inserted = conn.execute(
        "INSERT INTO form_templates (tin, form_code, fields_json, source)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(tin, form_code) DO NOTHING",
        params![
            tin,
            form_code,
            serde_json::to_string(fields)?,
            source.to_db()
        ],
    )?;
    if inserted == 0 {
        return Err(TaxProfileError::Conflict(format!(
            "Branch {tin} already has a {form_code} template; a branch has one template per form"
        )));
    }
    Ok(())
}

/// Store `fields` as the branch's template for `form_code`: over the one it
/// has (`exists`, keeping its id and creation time), else a new row.
fn write_template(
    conn: &Connection,
    tin: &str,
    form_code: &str,
    fields: &BTreeMap<String, TemplateField>,
    source: &TemplateSource,
    exists: bool,
) -> Result<()> {
    if !exists {
        return insert_template(conn, tin, form_code, fields, source);
    }
    conn.execute(
        "UPDATE form_templates SET fields_json = ?3, source = ?4, updated_at = datetime('now')
         WHERE tin = ?1 AND form_code = ?2",
        params![
            tin,
            form_code,
            serde_json::to_string(fields)?,
            source.to_db()
        ],
    )?;
    Ok(())
}

/// Make `codes` the active yearly forms of `(tin, year)` inside `conn`'s
/// transaction. Chosen forms become manual includes; every other entry becomes
/// a manual exclusion, so COR reconciliation cannot silently re-add it.
fn replace_yearly_forms(
    conn: &Connection,
    tin: &str,
    year: u16,
    codes: &BTreeSet<String>,
) -> Result<PerYearFormsSet> {
    let mut set = super::forms_set::query_per_year_forms(conn, tin, year)?;
    for entry in &mut set.entries {
        let chosen = codes.contains(&canonical_form_code(&entry.form_code));
        let manual = entry.source == FormSetSource::Manual;
        if chosen && !(entry.is_filing_active() && manual) {
            entry.apply_manual_decision(true, None);
        } else if !chosen && (entry.is_filing_active() || !manual || entry.needs_review()) {
            entry.apply_manual_decision(false, Some(REMOVED_FROM_YEARLY_LIST.to_string()));
        }
    }
    for code in codes {
        if !set
            .entries
            .iter()
            .any(|entry| canonical_form_code(&entry.form_code) == *code)
        {
            set.entries
                .push(FormSetEntry::from_code(code.clone(), FormSetSource::Manual));
        }
    }
    set.entries.sort_by(|a, b| a.form_code.cmp(&b.form_code));
    super::forms_set::execute_replace_per_year_forms(conn, tin, year, &set)?;
    Ok(set)
}

fn canonical_codes<I, S>(codes: I) -> Result<BTreeSet<String>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    codes
        .into_iter()
        .map(|code| {
            let code = canonical_form_code(code.as_ref());
            if code.is_empty() {
                Err(TaxProfileError::Invalid("Empty form code".to_string()))
            } else {
                Ok(code)
            }
        })
        .collect()
}

fn load_branch_settings(conn: &Connection, tin: &str) -> Result<BranchSettings> {
    let json: Option<Option<String>> = conn
        .query_row(
            "SELECT branch_json FROM profiles WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?;
    let json =
        json.ok_or_else(|| TaxProfileError::NotFound(format!("No branch with TIN {tin}")))?;
    Ok(json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default())
}

/// The profile keys this branch inherits from its head office, split into
/// every inherited key and the subset whose inheritance was explicitly
/// chosen. Legacy rows with no branch settings inherit nothing: every key is
/// their own.
pub(crate) fn inheritance_profile_keys_on(
    conn: &Connection,
    tin: &str,
) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let settings = load_branch_settings(conn, tin)?;
    let key = |field: &BranchField| profile_key(*field).to_owned();
    Ok((
        settings.inherited.iter().map(key).collect(),
        settings.explicit_inherited.iter().map(key).collect(),
    ))
}

/// The profile keys this branch inherits from its head office. Legacy rows
/// with no branch settings inherit nothing: every key is their own.
pub(crate) fn inherited_profile_keys_on(conn: &Connection, tin: &str) -> Result<BTreeSet<String>> {
    Ok(inheritance_profile_keys_on(conn, tin)?.0)
}

/// The branch's local display label, when the branch settings carry one.
/// `profiles.data_json.full_name` is not this: taxpayer-level saves copy the
/// taxpayer's name into every row, so only the branch settings can say what
/// label the branch screen uses.
pub(crate) fn branch_settings_name_on(conn: &Connection, tin: &str) -> Result<Option<String>> {
    Ok(load_branch_settings(conn, tin)?.name)
}

/// Whether the visible branch label is an edit the account has not yet
/// agreed. Only that provenance may be offered as an account rename.
pub(crate) fn branch_settings_name_edit_pending_on(conn: &Connection, tin: &str) -> Result<bool> {
    Ok(load_branch_settings(conn, tin)?.name_edit_pending)
}

/// Adopt the account row's current registered name as this branch's visible
/// label. Sync calls this only when the branch has no local label to preserve;
/// the adopted value is a baseline, not a rename the user typed.
pub(crate) fn adopt_branch_settings_name_on(
    conn: &Connection,
    tin: &str,
    name: &str,
) -> Result<()> {
    let mut settings = load_branch_settings(conn, tin)?;
    if settings.name.as_deref() == Some(name) && !settings.name_edit_pending {
        return Ok(());
    }
    settings.name = Some(name.to_owned());
    settings.name_edit_pending = false;
    conn.execute(
        "UPDATE profiles SET branch_json = ?2 WHERE tin = ?1",
        params![tin, serde_json::to_string(&settings)?],
    )?;
    Ok(())
}

/// Clear the pending rename once the visible label is the account-agreed name.
pub(crate) fn clear_branch_settings_name_edit_on(conn: &Connection, tin: &str) -> Result<()> {
    let mut settings = load_branch_settings(conn, tin)?;
    if !settings.name_edit_pending {
        return Ok(());
    }
    settings.name_edit_pending = false;
    conn.execute(
        "UPDATE profiles SET branch_json = ?2 WHERE tin = ?1",
        params![tin, serde_json::to_string(&settings)?],
    )?;
    Ok(())
}

/// Remember `year` as one of the branch's tax years (idempotent).
fn record_tax_year(conn: &Connection, tin: &str, year: u16) -> Result<()> {
    let mut settings = load_branch_settings(conn, tin)?;
    if settings.tax_years.insert(year) {
        conn.execute(
            "UPDATE profiles SET branch_json = ?2 WHERE tin = ?1",
            params![tin, serde_json::to_string(&settings)?],
        )?;
    }
    Ok(())
}

/// A branch's tax years: the ones added explicitly plus every year that has
/// a stored Forms Set (legacy and COR-era years included).
pub(crate) fn query_tax_years(conn: &Connection, tin: &str) -> Result<BTreeSet<u16>> {
    let mut years = load_branch_settings(conn, tin)?.tax_years;
    let mut stmt =
        conn.prepare("SELECT DISTINCT taxable_year FROM per_year_forms WHERE tin = ?1")?;
    for year in stmt.query_map([tin], |row| row.get::<_, i64>(0))? {
        if let Ok(year) = u16::try_from(year?) {
            years.insert(year);
        }
    }
    Ok(years)
}

fn active_codes(conn: &Connection, tin: &str, year: u16) -> Result<Vec<String>> {
    Ok(super::forms_set::query_per_year_forms(conn, tin, year)?.active_form_codes())
}

/// Every table keyed by a full TIN (`column` holds root + branch code).
/// `profiles` and `taxpayers` are handled separately by the TIN move.
const TIN_KEYED_TABLES: [(&str, &str); 13] = [
    ("form_drafts", "tin"),
    ("per_year_forms", "tin"),
    ("year_facts", "tin"),
    ("form_templates", "tin"),
    ("submissions", "tin"),
    ("submission_receipts", "tin"),
    ("legacy_filed_returns", "tin"),
    ("amendment_snapshots", "tin"),
    ("penalties_cache", "tin"),
    ("app_alerts", "tin"),
    ("data_providers", "profile_tin"),
    ("profile_calendar_links", "profile_tin"),
    ("profile_calendar_events", "profile_tin"),
];

fn root_matches(column: &str) -> String {
    format!("length({column}) >= 9 AND substr({column}, 1, 9) = ?1")
}

/// What a TIN move re-keys: a whole taxpayer (every key under a 9-digit
/// root) or one branch (exactly one full TIN).
enum KeyMove {
    Root { old: String, new: String },
    Tin { old: String, new: String },
}

impl KeyMove {
    fn old_key(&self) -> &str {
        match self {
            Self::Root { old, .. } | Self::Tin { old, .. } => old,
        }
    }

    fn new_key(&self) -> &str {
        match self {
            Self::Root { new, .. } | Self::Tin { new, .. } => new,
        }
    }

    /// Rows of `column` keyed by the value bound to `?1`.
    fn matches(&self, column: &str) -> String {
        match self {
            Self::Root { .. } => root_matches(column),
            Self::Tin { .. } => format!("{column} = ?1"),
        }
    }

    /// The new key, given the new value bound to `?2`.
    fn rekeyed(&self, column: &str) -> String {
        match self {
            Self::Root { .. } => format!("?2 || substr({column}, 10)"),
            Self::Tin { .. } => "?2".to_string(),
        }
    }

    /// Rewrite a TIN string stored inside an editable draft, keeping its
    /// format where it can (`123456789...` or `123-456-789-...`).
    fn moved_text(&self, text: &str) -> Option<String> {
        match self {
            Self::Root { old, new } => {
                if let Some(rest) = text.strip_prefix(old.as_str()) {
                    return Some(format!("{new}{rest}"));
                }
                let old_dashed = format_tin_root(old);
                text.strip_prefix(old_dashed.as_str())
                    .map(|rest| format!("{}{rest}", format_tin_root(new)))
            }
            Self::Tin { old, new } => {
                let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                (digits == *old
                    || super::profiles::canonical_legacy_filed_return_tin(&digits)
                        == super::profiles::canonical_legacy_filed_return_tin(old))
                .then(|| new.clone())
            }
        }
    }
}

/// Refuse a move whose target keys already hold rows (left by a removed
/// taxpayer or branch), so nothing unrelated merges into this one.
fn ensure_target_is_free(conn: &Connection, mv: &KeyMove, shown: &str) -> Result<()> {
    for (table, column) in TIN_KEYED_TABLES {
        let leftover: i64 = conn.query_row(
            &format!("SELECT count(*) FROM {table} WHERE {}", mv.matches(column)),
            [mv.new_key()],
            |row| row.get(0),
        )?;
        if leftover > 0 {
            return Err(TaxProfileError::Conflict(format!(
                "TIN {shown} still has {leftover} stored record(s) ({table}) from a removed \
                 taxpayer or branch; choose another number"
            )));
        }
    }
    Ok(())
}

/// Refuse while a return under the moved keys is in flight to the worker.
fn ensure_nothing_queued(conn: &Connection, mv: &KeyMove, what: &str) -> Result<()> {
    let queued: Vec<(String, i64)> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT form_code, taxable_year FROM form_drafts
             WHERE {} AND status = 'Queued' ORDER BY taxable_year, form_code",
            mv.matches("tin")
        ))?;
        stmt.query_map([mv.old_key()], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?
    };
    if queued.is_empty() {
        return Ok(());
    }
    let list = queued
        .iter()
        .map(|(code, year)| format!("{code} {year}"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(TaxProfileError::Conflict(format!(
        "A return is queued for submission ({list}). Wait for it to be submitted or take it \
         out of the queue, then change the {what}."
    )))
}

/// Re-key every TIN-keyed row (not `profiles` / `taxpayers`). Editable
/// Draft returns also get the `tin` inside their data rewritten and lose only
/// their email-box edit provenance, because a lent address belonged to the old
/// row; every other typed profile box keeps its provenance. Filed history
/// (returns, submissions, receipts, snapshots) keeps its content.
fn move_keyed_rows(conn: &Connection, mv: &KeyMove) -> Result<()> {
    let drafts: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, status, data_json FROM form_drafts WHERE {}",
            mv.matches("tin")
        ))?;
        stmt.query_map([mv.old_key()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<std::result::Result<_, _>>()?
    };
    for (id, status, data_json) in drafts {
        if super::drafts::filing_status_from_db(&status) != FilingStatus::Draft {
            continue;
        }
        let Ok(mut data) = serde_json::from_str::<Value>(&data_json) else {
            continue;
        };
        let moved = data
            .get("tin")
            .and_then(Value::as_str)
            .and_then(|text| mv.moved_text(text));
        let mut dirty = false;
        if let (Some(moved), Some(object)) = (moved, data.as_object_mut()) {
            object.insert("tin".into(), Value::from(moved));
            dirty = true;
        }
        dirty |= super::drafts::clear_email_profile_edit_provenance_in_data(&mut data);
        if dirty {
            conn.execute(
                "UPDATE form_drafts SET data_json = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&data)?],
            )?;
        }
    }

    for (table, column) in TIN_KEYED_TABLES {
        let sql = format!(
            "UPDATE {table} SET {column} = {} WHERE {}",
            mv.rekeyed(column),
            mv.matches(column)
        );
        conn.execute(&sql, params![mv.old_key(), mv.new_key()])?;
        // Legacy filed returns store the canonical 5-digit branch form.
        if let (KeyMove::Tin { old, new }, "legacy_filed_returns") = (mv, table) {
            let (old, new) = (
                super::profiles::canonical_legacy_filed_return_tin(old),
                super::profiles::canonical_legacy_filed_return_tin(new),
            );
            conn.execute(&sql, params![old, new])?;
        }
    }

    let prefix = crate::google_calendar::FORM_SELECTION_SETTING_PREFIX;
    match mv {
        KeyMove::Root { .. } => {
            // Templates copied from a branch of this taxpayer keep pointing at it.
            conn.execute(
                "UPDATE form_templates SET source = 'copy:' || ?2 || substr(source, 15)
                 WHERE source LIKE 'copy:%' AND substr(source, 6, 9) = ?1",
                params![mv.old_key(), mv.new_key()],
            )?;
            conn.execute(
                "UPDATE settings SET key = ?3 || ?2 || substr(key, length(?3) + 10)
                 WHERE substr(key, 1, length(?3)) = ?3
                   AND substr(key, length(?3) + 1, 9) = ?1",
                params![mv.old_key(), mv.new_key(), prefix],
            )?;
        }
        KeyMove::Tin { .. } => {
            conn.execute(
                "UPDATE form_templates SET source = 'copy:' || ?2 WHERE source = 'copy:' || ?1",
                params![mv.old_key(), mv.new_key()],
            )?;
            conn.execute(
                "UPDATE settings SET key = ?3 || ?2 WHERE key = ?3 || ?1",
                params![mv.old_key(), mv.new_key(), prefix],
            )?;
        }
    }
    Ok(())
}

/// Who already holds `root`, for the Conflict message.
fn holder_of_root(conn: &Connection, root: &str) -> Result<Option<String>> {
    if let Some(name) = conn
        .query_row(
            "SELECT name FROM taxpayers WHERE tin_root = ?1",
            [root],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        return Ok(Some(name));
    }
    let profile: Option<String> = conn
        .query_row(
            &format!(
                "SELECT data_json FROM profiles WHERE {} ORDER BY id LIMIT 1",
                root_matches("tin")
            ),
            [root],
            |row| row.get(0),
        )
        .optional()?;
    Ok(profile.map(|json| {
        let data: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
        match str_field(&data, "full_name") {
            "" => "another taxpayer".to_string(),
            name => name.to_string(),
        }
    }))
}

struct ReturnRow {
    tin: String,
    form_code: String,
    status: String,
    data_json: String,
}

fn load_return(conn: &Connection, draft_id: i64) -> Result<ReturnRow> {
    conn.query_row(
        "SELECT tin, form_code, status, data_json FROM form_drafts WHERE id = ?1",
        [draft_id],
        |row| {
            Ok(ReturnRow {
                tin: row.get(0)?,
                form_code: row.get(1)?,
                status: row.get(2)?,
                data_json: row.get(3)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| TaxProfileError::NotFound(format!("No return with id {draft_id}")))
}

// =========================================================================
// Year facts (owner decisions 4-7) — `year_facts`
// =========================================================================

/// What a refused election change says.
/// Why the year's recorded 8% or graduated choice cannot change right now,
/// or `None` when it can: a return that carries it was filed (decision 7,
/// for good), or one is waiting to send (until its queue is cancelled: a
/// queued return must not go out carrying a choice the year no longer has).
pub(crate) fn election_change_refusal_on(
    conn: &Connection,
    tin: &str,
    year: u16,
) -> std::result::Result<Option<String>, DbError> {
    if election_locked_on(conn, tin, year)? {
        return Ok(Some(election_locked_message(year)));
    }
    let Some(root) = tin.get(..9) else {
        return Ok(None);
    };
    let queued: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM form_drafts
             WHERE {} AND taxable_year = ?2
               AND form_code IN ('2551Q', '1701Q', '1701')
               AND status = 'Queued'",
            root_matches("tin")
        ),
        params![root, i64::from(year)],
        |row| row.get(0),
    )?;
    Ok((queued > 0).then(|| {
        format!(
            "The 8% or graduated choice for {year} cannot change while a return that carries it is waiting to send. Cancel that return's queue first."
        )
    }))
}

/// An income type that chooses between 8% and graduated rates.
fn chooses_a_rate(classification: Option<&crate::profile::TaxClassification>) -> bool {
    matches!(
        classification,
        Some(
            crate::profile::TaxClassification::SelfEmployed
                | crate::profile::TaxClassification::MixedIncome
        )
    )
}

fn election_locked_message(year: u16) -> String {
    format!(
        "The 8% or graduated choice for {year} cannot change: a return that carries it was already filed."
    )
}

fn read_year_facts(
    conn: &Connection,
    tin: &str,
    year: u16,
) -> std::result::Result<Option<YearFacts>, DbError> {
    let json: Option<String> = conn
        .query_row(
            "SELECT facts_json FROM year_facts WHERE tin = ?1 AND taxable_year = ?2",
            params![tin, i64::from(year)],
            |row| row.get(0),
        )
        .optional()?;
    Ok(json.as_deref().map(serde_json::from_str).transpose()?)
}

/// Parse a stored `updated_at` — sqlite's `datetime('now')` shape or an
/// ISO-ish date — into a timestamp. The import compares these as timestamps,
/// never as strings.
fn parse_stored_timestamp_shape(ts: &str) -> Option<chrono::NaiveDateTime> {
    let trimmed = ts.trim();
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(trimmed, format) {
            return Some(parsed);
        }
    }
    // RFC 3339 with a zone — `Z` or an offset like `+08:00` — compares by its
    // UTC instant.
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(parsed.naive_utc());
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return date.and_hms_opt(0, 0, 0);
    }
    None
}

pub(crate) fn canonical_stored_timestamp(ts: &str) -> Option<String> {
    parse_stored_timestamp_shape(ts).map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string())
}

pub(crate) fn parse_stored_timestamp(ts: &str) -> Option<chrono::NaiveDateTime> {
    let parsed = parse_stored_timestamp_shape(ts)?;
    // A stamp far ahead of this device's clock is clock skew or a bad backup,
    // never evidence that its row is newer. Treating it as unreadable makes
    // the comparison conservative in both directions.
    if parsed > chrono::Utc::now().naive_utc() + chrono::Duration::hours(24) {
        None
    } else {
        Some(parsed)
    }
}

/// Whether `ts` is shaped as a timestamp but is too far ahead of this clock
/// to trust. Unlike a malformed stamp, that is not evidence the row is
/// unreadable: import comparisons treat the row as undated.
pub(crate) fn far_future_stored_timestamp(ts: &str) -> bool {
    parse_stored_timestamp_shape(ts)
        .is_some_and(|parsed| parsed > chrono::Utc::now().naive_utc() + chrono::Duration::hours(24))
}

/// Whether a record timestamped `incoming` may replace one timestamped
/// `existing` (both optional). No existing record: yes. An existing record
/// the file cannot date (a legacy archive): no — an older file must never
/// overwrite what is here. Otherwise the timestamps decide as timestamps.
pub(crate) fn import_timestamp_allows(existing: Option<&str>, incoming: Option<&str>) -> bool {
    let had_existing = existing.is_some();
    let existing = existing.filter(|stamp| !far_future_stored_timestamp(stamp));
    match (existing, incoming) {
        // `None`/`None` is an empty slot only when there was no existing row.
        // A far-future existing stamp becomes an undated row instead, and two
        // undated copies never replace one another.
        (None, None) => !had_existing,
        // A far-future incoming stamp is not trusted evidence and never beats
        // an undated device row.
        (None, Some(incoming)) => parse_stored_timestamp(incoming).is_some(),
        (Some(_), None) => false,
        (Some(existing), Some(incoming)) => {
            match (
                parse_stored_timestamp(existing),
                parse_stored_timestamp(incoming),
            ) {
                (Some(existing), Some(incoming)) => incoming > existing,
                _ => false,
            }
        }
    }
}

/// `write_year_facts` only where the file's record is not older than the
/// stored one. Returns whether it wrote.
pub(crate) fn write_year_facts_if_newer(
    conn: &Connection,
    tin: &str,
    year: u16,
    facts: &YearFacts,
    incoming_updated_at: Option<&str>,
) -> std::result::Result<bool, DbError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT updated_at FROM year_facts WHERE tin = ?1 AND taxable_year = ?2",
            params![tin, i64::from(year)],
            |row| row.get(0),
        )
        .optional()?;
    if !import_timestamp_allows(existing.as_deref(), incoming_updated_at) {
        return Ok(false);
    }
    // The record keeps the file's time, so a later import from another
    // device compares against when the facts were really written, not when
    // they were imported.
    conn.execute(
        "INSERT INTO year_facts (tin, taxable_year, facts_json, updated_at)
         VALUES (?1, ?2, ?3, COALESCE(?4, datetime('now')))
         ON CONFLICT(tin, taxable_year)
         DO UPDATE SET facts_json = excluded.facts_json,
                       updated_at = COALESCE(?4, datetime('now'))",
        params![
            tin,
            i64::from(year),
            serde_json::to_string(facts)?,
            incoming_updated_at
        ],
    )?;
    Ok(true)
}

pub(crate) fn write_year_facts(
    conn: &Connection,
    tin: &str,
    year: u16,
    facts: &YearFacts,
) -> std::result::Result<(), DbError> {
    write_year_facts_stamped(conn, tin, year, facts, None)
}

/// `write_year_facts` keeping the stamp it is given: an import writes the
/// file's time, so a later import from another device compares against when
/// the facts were really written, not when they were imported.
pub(crate) fn write_year_facts_stamped(
    conn: &Connection,
    tin: &str,
    year: u16,
    facts: &YearFacts,
    stamp: Option<&str>,
) -> std::result::Result<(), DbError> {
    conn.execute(
        "INSERT INTO year_facts (tin, taxable_year, facts_json, updated_at)
         VALUES (?1, ?2, ?3, COALESCE(?4, datetime('now')))
         ON CONFLICT(tin, taxable_year)
         DO UPDATE SET facts_json = excluded.facts_json,
                       updated_at = COALESCE(?4, datetime('now'))",
        params![tin, i64::from(year), serde_json::to_string(facts)?, stamp],
    )?;
    Ok(())
}

/// An imported archive's forms list for `year`: `codes` become the year's
/// hand-picked forms and `year` one of the branch's tax years, inside the
/// caller's transaction.
pub(crate) fn restore_yearly_forms(
    conn: &Connection,
    tin: &str,
    year: u16,
    codes: &[String],
    incoming_updated_at: Option<&str>,
) -> Result<bool> {
    let codes = canonical_codes(codes)?;
    let existing: Option<String> = conn
        .query_row(
            "SELECT MAX(updated_at) FROM per_year_forms WHERE tin = ?1 AND taxable_year = ?2",
            params![tin, i64::from(year)],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    // An older file never overwrites the year's forms list; a legacy file
    // with no timestamp writes only into a year that has none.
    let allowed = import_timestamp_allows(existing.as_deref(), incoming_updated_at)
        && (!codes.is_empty()
            || !super::forms_set::query_per_year_forms(conn, tin, year)?.is_empty());
    if allowed {
        replace_yearly_forms(conn, tin, year, &codes)?;
        // The list keeps the file's time, so a later import from another
        // device compares against when the list was really written.
        if let Some(incoming) = incoming_updated_at {
            conn.execute(
                "UPDATE per_year_forms SET updated_at = ?3
                 WHERE tin = ?1 AND taxable_year = ?2",
                params![tin, i64::from(year), incoming],
            )?;
        }
    }
    record_tax_year(conn, tin, year)?;
    Ok(allowed)
}

/// Every stored record of `tin`, by year.
/// The facts a branch's archive carries for each year it has a record or a
/// tax year: its EFFECTIVE facts, so the income type, the 8% or graduated
/// choice and the EOPT tier the head office holds for it travel with a
/// branch that is exported on its own.
pub(crate) fn year_facts_for_export(
    conn: &Connection,
    tin: &str,
) -> std::result::Result<BTreeMap<u16, YearFacts>, DbError> {
    let mut years: BTreeSet<u16> = list_year_facts(conn, tin)?.into_keys().collect();
    years.extend(query_tax_years(conn, tin).map_err(|error| DbError::Other(error.to_string()))?);
    let mut records = BTreeMap::new();
    for year in years {
        records.insert(year, effective_year_facts_on(conn, tin, year)?.facts);
    }
    Ok(records)
}

/// Put an archive's facts for `year` back. The branch's own facts go to its
/// record. The head-office facts go to the head office's record, and only
/// where it has none: an import never overwrites what the head office
/// already holds for every branch. A branch whose taxpayer has no head
/// office here holds them itself.
pub(crate) fn restore_year_facts(
    conn: &Connection,
    tin: &str,
    year: u16,
    facts: &YearFacts,
    incoming_updated_at: Option<&str>,
) -> std::result::Result<bool, DbError> {
    let head_tin = head_office_tin_of(conn, tin)?;
    if head_tin == tin {
        return write_year_facts_if_newer(conn, tin, year, facts, incoming_updated_at);
    }
    let own = YearFacts {
        tax_classification: None,
        income_tax_election: None,
        election_source: None,
        eopt_tier: None,
        ..facts.clone()
    };
    let own_written = write_year_facts_if_newer(conn, tin, year, &own, incoming_updated_at)?;
    // Read the head row as it is, seeding IN MEMORY only: a seed the merge
    // itself creates is not knowledge, it must never reach the table when
    // nothing is filled — its fresh stamp would refuse a later head archive
    // stamped earlier, and the real facts would drop.
    let existing_head = read_year_facts(conn, &head_tin, year)?;
    let head_existed = existing_head.is_some();
    let mut head = match existing_head {
        Some(facts) => facts,
        None => seed_year_facts(conn, &head_tin, year, true)?,
    };
    let mut filled = false;
    if head.tax_classification.is_none() {
        head.tax_classification = facts.tax_classification.clone();
        filled |= facts.tax_classification.is_some();
    }
    if head.income_tax_election.is_none() {
        head.income_tax_election = facts.income_tax_election.clone();
        head.election_source = facts.election_source.clone();
        filled |= facts.income_tax_election.is_some();
    }
    if head.eopt_tier.is_none() {
        head.eopt_tier = facts.eopt_tier.clone();
        filled |= facts.eopt_tier.is_some();
    }
    if !filled {
        // Nothing the head lacks: the merge writes nothing, so a file can
        // never overwrite or re-stamp the head office's own facts.
        return Ok(own_written);
    }
    // The write carries the LATER of the row's own stamp and the file's:
    // filled fields are newer knowledge, but the stamp never moves backward,
    // so a later head archive can never overwrite a newer election by
    // carrying an older time.
    let existing_stamp: Option<String> = if head_existed {
        conn.query_row(
            "SELECT updated_at FROM year_facts WHERE tin = ?1 AND taxable_year = ?2",
            params![head_tin, i64::from(year)],
            |row| row.get(0),
        )
        .optional()?
    } else {
        None
    };
    let stamp = match (existing_stamp.as_deref(), incoming_updated_at) {
        (Some(existing), Some(incoming)) => {
            let existing_time = parse_stored_timestamp(existing);
            let incoming_time = parse_stored_timestamp(incoming);
            match (existing_time, incoming_time) {
                (Some(existing_time), Some(incoming_time)) if incoming_time > existing_time => {
                    Some(incoming)
                }
                (Some(_), _) => Some(existing),
                _ => Some(incoming),
            }
        }
        (Some(existing), None) => Some(existing),
        (None, incoming) => incoming,
    };
    write_year_facts_stamped(conn, &head_tin, year, &head, stamp)?;
    Ok(true)
}

pub(crate) fn list_year_facts(
    conn: &Connection,
    tin: &str,
) -> std::result::Result<BTreeMap<u16, YearFacts>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT taxable_year, facts_json FROM year_facts WHERE tin = ?1 ORDER BY taxable_year",
    )?;
    let rows = stmt.query_map([tin], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut records = BTreeMap::new();
    for row in rows {
        let (year, json) = row?;
        if let Ok(year) = u16::try_from(year) {
            records.insert(year, serde_json::from_str(&json)?);
        }
    }
    Ok(records)
}

/// The flat profile stored for `tin`, or `None` when there is none or this
/// build cannot read it.
fn flat_profile(
    conn: &Connection,
    tin: &str,
) -> std::result::Result<Option<TaxpayerProfile>, DbError> {
    let json: Option<String> = conn
        .query_row(
            "SELECT data_json FROM profiles WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .optional()?;
    Ok(json.and_then(|json| serde_json::from_str(&json).ok()))
}

/// The row that holds `tin`'s head-office facts: the taxpayer's head office
/// (its lowest-id zero branch), or `tin` itself when there is none.
fn head_office_tin_of(conn: &Connection, tin: &str) -> std::result::Result<String, DbError> {
    let Some(root) = tin.get(..9) else {
        return Ok(tin.to_string());
    };
    let head: Option<String> = conn
        .query_row(
            "SELECT tin FROM profiles
             WHERE length(tin) > 9 AND substr(tin, 1, 9) = ?1
               AND substr(tin, 10) NOT GLOB '*[^0]*'
             ORDER BY id LIMIT 1",
            [root],
            |row| row.get(0),
        )
        .optional()?;
    Ok(head.unwrap_or_else(|| tin.to_string()))
}

/// The `form_drafts.tin` keys under `tin`'s root.
fn branch_tins_of(conn: &Connection, tin: &str) -> std::result::Result<Vec<String>, DbError> {
    let Some(root) = tin.get(..9) else {
        return Ok(vec![tin.to_string()]);
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT tin FROM profiles WHERE {} ORDER BY id",
        root_matches("tin")
    ))?;
    let tins = stmt
        .query_map([root], |row| row.get(0))?
        .collect::<std::result::Result<Vec<String>, _>>()?;
    Ok(tins)
}

/// "2551Qv2018" -> "2551Q"; the profile manager's own entries -> "Tax profile".
fn election_source_label(source_form: &str) -> String {
    let code = source_form.trim();
    for form in ["2551Q", "1701Q", "1701"] {
        if code.starts_with(form) {
            return form.to_string();
        }
    }
    match code {
        "" | "profile_manager" => "Tax profile".to_string(),
        other => other.to_string(),
    }
}

/// The flat `tax_elections` entries of `year` that speak for the head
/// office `head_tin`: its own, else `prefer_tin`'s, else the first branch's
/// under the root that has some.
fn flat_year_elections(
    conn: &Connection,
    head_tin: &str,
    prefer_tin: &str,
    year: u16,
) -> std::result::Result<Vec<TaxElectionHistory>, DbError> {
    let mut order = vec![head_tin.to_string(), prefer_tin.to_string()];
    order.extend(branch_tins_of(conn, head_tin)?);
    for tin in order {
        if let Some(profile) = flat_profile(conn, &tin)? {
            let entries: Vec<TaxElectionHistory> = profile
                .tax_elections
                .iter()
                .filter(|entry| entry.taxable_year == year)
                .cloned()
                .collect();
            if !entries.is_empty() {
                return Ok(entries);
            }
        }
    }
    Ok(Vec::new())
}

/// The one election `entries` record, with where it was made.
fn election_of_entries(
    entries: &[TaxElectionHistory],
    year: u16,
) -> (Option<IncomeTaxElection>, Option<String>) {
    let election = crate::tax_profile::year_facts::election_of_ledger(entries, year);
    let source = election.as_ref().and_then(|election| {
        entries
            .iter()
            .find(|entry| &entry.election == election)
            .map(|entry| election_source_label(&entry.source_form))
    });
    (election, source)
}

/// The record a year without one reads as: the branch's nearest earlier
/// record (every fact but the election), else its flat profile fields;
/// with `as_head`, the year's flat election too.
fn seed_year_facts(
    conn: &Connection,
    tin: &str,
    year: u16,
    as_head: bool,
) -> std::result::Result<YearFacts, DbError> {
    let earlier = list_year_facts(conn, tin)?
        .range(..year)
        .next_back()
        .map(|(_, facts)| facts.carried_to_next_year());
    let mut facts = match earlier {
        Some(facts) => facts,
        None => flat_profile(conn, tin)?
            .map(|profile| YearFacts::from_flat_profile(&profile))
            .unwrap_or_default(),
    };
    facts.income_tax_election = None;
    facts.election_source = None;
    if !as_head {
        // A branch's own record holds only the facts it owns.
        facts.tax_classification = None;
        facts.eopt_tier = None;
    }
    if as_head {
        let entries = flat_year_elections(conn, tin, tin, year)?;
        (facts.income_tax_election, facts.election_source) = election_of_entries(&entries, year);
    }
    Ok(facts)
}

/// `tin`'s stored record for `year`, written from its seed first when the
/// year has none.
fn ensure_year_facts(
    conn: &Connection,
    tin: &str,
    year: u16,
) -> std::result::Result<YearFacts, DbError> {
    if let Some(facts) = read_year_facts(conn, tin, year)? {
        return Ok(facts);
    }
    let as_head = head_office_tin_of(conn, tin)? == tin;
    let facts = seed_year_facts(conn, tin, year, as_head)?;
    write_year_facts(conn, tin, year, &facts)?;
    Ok(facts)
}

/// `tin`'s effective facts for `year`: the head office's record for the
/// facts it owns, the branch's own for the rest (each the stored record,
/// else its seed).
pub(crate) fn effective_year_facts_on(
    conn: &Connection,
    tin: &str,
    year: u16,
) -> std::result::Result<EffectiveYearFacts, DbError> {
    let head_tin = head_office_tin_of(conn, tin)?;
    let own = match read_year_facts(conn, tin, year)? {
        Some(facts) => facts,
        None => seed_year_facts(conn, tin, year, head_tin == tin)?,
    };
    let stored_head = read_year_facts(conn, &head_tin, year)?;
    let election_recorded = stored_head.is_some();
    let head = match stored_head {
        Some(facts) => facts,
        None if head_tin == tin => own.clone(),
        None => seed_year_facts(conn, &head_tin, year, true)?,
    };
    let fallback_elections = if election_recorded {
        Vec::new()
    } else {
        flat_year_elections(conn, &head_tin, tin, year)?
    };
    Ok(EffectiveYearFacts {
        tin: tin.to_string(),
        year,
        facts: YearFacts {
            tax_classification: head.tax_classification,
            income_tax_election: head.income_tax_election,
            election_source: head.election_source,
            eopt_tier: head.eopt_tier,
            ..own
        },
        head_office_tin: head_tin,
        election_recorded,
        fallback_elections,
    })
}

/// `profile` with its year's effective facts laid over the flat fields.
pub(crate) fn overlay_profile_for_year(
    conn: &Connection,
    profile: &mut TaxpayerProfile,
    year: u16,
) -> std::result::Result<(), DbError> {
    let effective = effective_year_facts_on(conn, &profile.tin.full(), year)?;
    crate::tax_profile::overlay_year_facts(profile, &effective);
    Ok(())
}

/// Decision 7: the year's election is locked once a 2551Q, 1701Q or 1701
/// of any branch of the taxpayer is past Queued for the year. A Submitted
/// return the worker only simulated (`submitted_dry_run`, top level or
/// under `lifecycle`, read as [`super::Database::draft_submitted_via_relay`]
/// reads its flag) reached nobody: it locks nothing. The JSON is read inside
/// `CASE WHEN json_valid(..)`: SQLite does not promise to stop an `AND` early,
/// and `json_type` on a row that is not JSON fails the whole query.
pub(crate) fn election_locked_on(
    conn: &Connection,
    tin: &str,
    year: u16,
) -> std::result::Result<bool, DbError> {
    let Some(root) = tin.get(..9) else {
        return Ok(false);
    };
    let filed: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM form_drafts
             WHERE {} AND taxable_year = ?2
               AND form_code IN ('2551Q', '1701Q', '1701')
               AND status IN ('Submitted', 'Filed', 'Confirmed', 'Paid')
               AND NOT (status IN ('Submitted', 'Filed')
                        AND (CASE WHEN json_valid(data_json)
                                  THEN COALESCE(NULLIF(json_type(data_json, '$.submitted_dry_run'), 'null'),
                                                json_type(data_json, '$.lifecycle.submitted_dry_run'), 'false') = 'true'
                                  ELSE 0 END))",
            root_matches("tin")
        ),
        params![root, i64::from(year)],
        |row| row.get(0),
    )?;
    if filed == 0 {
        return Ok(false);
    }
    // A year with no choice recorded has nothing a filed return could carry
    // (a return filed before the choice was kept, or one whose Item 13 did
    // not apply): the first answer is still allowed, and locks from then on.
    // Without this the row read "Not chosen" and could never be answered.
    let recorded = effective_year_facts_on(conn, tin, year)?
        .facts
        .income_tax_election
        .is_some();
    Ok(recorded)
}

/// Whether two elections are the same 8% or graduated choice.
fn same_choice(left: Option<&IncomeTaxElection>, right: Option<&IncomeTaxElection>) -> bool {
    let eight = |election: &IncomeTaxElection| *election == IncomeTaxElection::EightPercent;
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => eight(left) == eight(right),
        _ => false,
    }
}

/// Write `election` as the year's choice on the head office's record of
/// `tin`'s taxpayer, made on `source`. A graduated answer over a recorded
/// graduated one keeps the recorded deduction method. Refused, unwritten,
/// when the choice changes and the year is locked.
pub(crate) fn record_year_election_on(
    conn: &Connection,
    tin: &str,
    year: u16,
    election: IncomeTaxElection,
    source: &str,
) -> std::result::Result<(), DbError> {
    let head_tin = head_office_tin_of(conn, tin)?;
    let current = effective_year_facts_on(conn, tin, year)?;
    let recorded = current.facts.income_tax_election.as_ref();
    if same_choice(recorded, Some(&election)) && current.election_recorded {
        return Ok(());
    }
    if recorded.is_some()
        && !same_choice(recorded, Some(&election))
        && let Some(refusal) = election_change_refusal_on(conn, tin, year)?
    {
        return Err(DbError::Other(refusal));
    }
    let mut facts = ensure_year_facts(conn, &head_tin, year)?;
    if !same_choice(facts.income_tax_election.as_ref(), Some(&election)) {
        facts.income_tax_election = Some(election);
        facts.election_source = Some(source.to_string());
    }
    write_year_facts(conn, &head_tin, year, &facts)
}

/// v23's one-time fill (see `migrations::migrate_v23_year_facts`). Returns
/// the number of records written.
pub(crate) fn backfill_year_facts(conn: &Connection) -> std::result::Result<usize, DbError> {
    struct Branch {
        tin: String,
        profile: TaxpayerProfile,
        years: BTreeSet<u16>,
    }
    let rows: Vec<(String, String, Option<String>)> = {
        let mut stmt = conn.prepare(
            "SELECT tin, data_json, branch_json FROM profiles
             WHERE length(tin) >= 9 ORDER BY id",
        )?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?
    };
    let mut by_root: BTreeMap<String, Vec<Branch>> = BTreeMap::new();
    for (tin, data_json, branch_json) in rows {
        let Ok(mut profile) = serde_json::from_str::<TaxpayerProfile>(&data_json) else {
            tracing::warn!(
                tin = %crate::logging::tin_for_log(&tin),
                "v23: skipping a profile this build cannot read"
            );
            continue;
        };
        profile.normalize_profile_version_review_statuses();
        let mut years: BTreeSet<u16> = branch_json
            .as_deref()
            .and_then(|json| serde_json::from_str::<BranchSettings>(json).ok())
            .map(|settings| settings.tax_years)
            .unwrap_or_default();
        let mut stmt =
            conn.prepare("SELECT DISTINCT taxable_year FROM per_year_forms WHERE tin = ?1")?;
        for year in stmt.query_map([&tin], |row| row.get::<_, i64>(0))? {
            if let Ok(year) = u16::try_from(year?) {
                years.insert(year);
            }
        }
        by_root
            .entry(tin[..9].to_string())
            .or_default()
            .push(Branch {
                tin,
                profile,
                years,
            });
    }

    let mut written = 0;
    let mut insert =
        |tin: &str, year: u16, facts: &YearFacts| -> std::result::Result<(), DbError> {
            written += conn.execute(
            "INSERT OR IGNORE INTO year_facts (tin, taxable_year, facts_json) VALUES (?1, ?2, ?3)",
            params![tin, i64::from(year), serde_json::to_string(facts)?],
        )?;
            Ok(())
        };
    for branches in by_root.values() {
        let head = branches
            .iter()
            .position(|branch| is_head_office_code(&branch.tin[9..]));
        let election_years = |branch: &Branch| -> BTreeSet<u16> {
            branch
                .profile
                .tax_elections
                .iter()
                .map(|entry| entry.taxable_year)
                .collect()
        };
        for (index, branch) in branches.iter().enumerate() {
            let is_head = head.is_none_or(|head| head == index);
            let mut years = branch.years.clone();
            if is_head {
                years.extend(election_years(branch));
                if head.is_some() {
                    for other in branches {
                        years.extend(other.years.iter().copied());
                        years.extend(election_years(other));
                    }
                }
            }
            for year in years {
                let mut facts = YearFacts::backfill(&branch.profile, year);
                if is_head {
                    let speakers = std::iter::once(branch).chain(
                        branches
                            .iter()
                            .filter(|other| head.is_some() && other.tin != branch.tin),
                    );
                    for speaker in speakers {
                        let entries: Vec<TaxElectionHistory> = speaker
                            .profile
                            .tax_elections
                            .iter()
                            .filter(|entry| entry.taxable_year == year)
                            .cloned()
                            .collect();
                        if !entries.is_empty() {
                            (facts.income_tax_election, facts.election_source) =
                                election_of_entries(&entries, year);
                            break;
                        }
                    }
                } else {
                    facts.tax_classification = None;
                    facts.eopt_tier = None;
                }
                insert(&branch.tin, year, &facts)?;
            }
        }
    }
    Ok(written)
}

impl Database {
    // =====================================================================
    // Taxpayers
    // =====================================================================

    /// Every taxpayer with its branches (head office first).
    pub fn list_taxpayers(&self) -> Result<Vec<TaxpayerWithBranches>> {
        let roots: Vec<String> = {
            let mut stmt = self
                .conn
                .prepare("SELECT tin_root FROM taxpayers ORDER BY name COLLATE NOCASE, tin_root")?;
            stmt.query_map([], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?
        };
        roots
            .iter()
            .filter_map(|root| self.get_taxpayer(root).transpose())
            .collect()
    }

    pub fn get_taxpayer(&self, tin_root: &str) -> Result<Option<TaxpayerWithBranches>> {
        let root = parse_tin_root(tin_root)?;
        let Some(taxpayer) = load_taxpayer(&self.conn, &root)? else {
            return Ok(None);
        };
        let branches = resolve_all(&load_branch_rows(&self.conn, &root)?);
        Ok(Some(TaxpayerWithBranches { taxpayer, branches }))
    }

    /// Create a taxpayer and its `00000` head office.
    pub fn create_taxpayer(&self, new: NewTaxpayer) -> Result<TaxpayerWithBranches> {
        let root = parse_tin_root(&new.tin_root)?;
        reject_reserved_tin_root(&root)?;
        let name = non_empty(&new.name, "Taxpayer name")?;
        let tx = self.conn.unchecked_transaction()?;
        let taken = tx
            .query_row(
                "SELECT 1 FROM taxpayers WHERE tin_root = ?1
                 UNION SELECT 1 FROM profiles WHERE substr(tin, 1, 9) = ?1",
                [&root],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if taken {
            return Err(TaxProfileError::Conflict(format!(
                "A taxpayer with TIN root {root} already exists"
            )));
        }
        let data = TaxpayerData {
            birth_date: new.birth_date,
            grouping_review: None,
            taxpayer_type_confirmed: true,
        };
        tx.execute(
            "INSERT INTO taxpayers (tin_root, name, taxpayer_type, data_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                root,
                name,
                taxpayer_type_str(&new.taxpayer_type)?,
                serde_json::to_string(&data)?
            ],
        )?;
        tx.execute(
            "DELETE FROM settings WHERE key = ?1",
            [deleted_taxpayer_root_key(&root)],
        )?;
        clear_deleted_taxpayer_branches(&tx, &root)?;
        let taxpayer = load_taxpayer(&tx, &root)?.expect("inserted above");
        let head_tin = format!("{root}00000");
        tx.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            params![
                &head_tin,
                new_profile_json(&taxpayer, &root, "00000", &new.head_office)?
            ],
        )?;
        tx.commit()?;
        self.get_taxpayer(&root)?
            .ok_or_else(|| TaxProfileError::NotFound(root))
    }

    /// Update taxpayer-level facts and write them through to every branch's
    /// stored profile, so legacy readers see the same name and type.
    pub fn update_taxpayer(&self, tin_root: &str, update: TaxpayerUpdate) -> Result<Taxpayer> {
        let root = parse_tin_root(tin_root)?;
        let tx = self.conn.unchecked_transaction()?;
        let mut taxpayer = load_taxpayer(&tx, &root)?
            .ok_or_else(|| TaxProfileError::NotFound(format!("No taxpayer {root}")))?;
        if let Some(name) = &update.name {
            taxpayer.name = non_empty(name, "Taxpayer name")?;
        }
        if let Some(taxpayer_type) = update.taxpayer_type {
            taxpayer.taxpayer_type = taxpayer_type;
            taxpayer.taxpayer_type_confirmed = true;
        }
        if let Some(birth_date) = update.birth_date {
            taxpayer.birth_date = birth_date;
        }
        let mut data = load_taxpayer_data(&tx, &root)?;
        data.birth_date = taxpayer.birth_date;
        data.taxpayer_type_confirmed = taxpayer.taxpayer_type_confirmed;
        tx.execute(
            "UPDATE taxpayers
             SET name = ?2, taxpayer_type = ?3, data_json = ?4, updated_at = datetime('now')
             WHERE tin_root = ?1",
            params![
                root,
                taxpayer.name,
                taxpayer_type_str(&taxpayer.taxpayer_type)?,
                serde_json::to_string(&data)?
            ],
        )?;
        let updates = [
            ("full_name", Value::from(taxpayer.name.clone())),
            (
                "taxpayer_type",
                serde_json::to_value(&taxpayer.taxpayer_type)?,
            ),
            ("birth_date", serde_json::to_value(taxpayer.birth_date)?),
            (
                "taxpayer_type_confirmed",
                Value::from(taxpayer.taxpayer_type_confirmed),
            ),
        ];
        for row in load_branch_rows(&tx, &root)? {
            write_profile_keys(&tx, &row.tin, &updates)?;
        }
        tx.commit()?;
        load_taxpayer(&self.conn, &root)?.ok_or_else(|| TaxProfileError::NotFound(root))
    }

    /// The taxpayer's PIN hash and authenticator secret (one pair per TIN
    /// root, shared by every branch).
    pub fn taxpayer_credentials(&self, tin_root: &str) -> Result<TaxpayerCredentials> {
        let root = parse_tin_root(tin_root)?;
        self.conn
            .query_row(
                "SELECT pin_hash, totp_secret FROM taxpayers WHERE tin_root = ?1",
                [&root],
                |row| {
                    Ok(TaxpayerCredentials {
                        pin_hash: row.get(0)?,
                        totp_secret: row.get(1)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| {
                TaxProfileError::NotFound(format!(
                    "No taxpayer with TIN {}",
                    format_tin_root(&root)
                ))
            })
    }

    /// Set (`Some`) or clear (`None`) the taxpayer's PIN hash.
    pub fn set_taxpayer_pin_hash(&self, tin_root: &str, pin_hash: Option<&str>) -> Result<()> {
        self.set_taxpayer_credential(tin_root, "pin_hash", pin_hash)
    }

    /// The owner-mediated client-PIN write, in one room-database commit: the exact branch TIN
    /// resolves to its nine-digit root, client handoff must still be on, the solo owner and the
    /// reserved help-desk root are refused, stale branch copies are cleared, and a client sign-in
    /// record naming this root is removed. Answers the root written.
    pub fn write_client_pin_hash_for_profile(
        &self,
        tin: &str,
        pin_hash: Option<&str>,
        still_current: impl FnOnce() -> bool,
    ) -> Result<String> {
        let tx = self.conn.unchecked_transaction()?;
        let root = tx
            .query_row(
                "SELECT substr(tin, 1, 9) FROM profiles WHERE tin = ?1",
                [tin],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| TaxProfileError::NotFound(format!("No tax profile with TIN {tin}")))?;
        reject_reserved_tin_root(&root)?;
        let handoff = tx
            .query_row(
                "SELECT value FROM settings WHERE key = 'client_handoff'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if handoff.as_deref() != Some("1") {
            return Err(TaxProfileError::Invalid(
                "Turn client sign-in on before setting a client PIN.".into(),
            ));
        }
        let solo_root = tx
            .query_row(
                "SELECT admin.value FROM settings mode
                 JOIN settings admin ON admin.key = 'admin_tin_root'
                 WHERE mode.key = 'access_mode' AND mode.value = 'solo'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if solo_root.as_deref() == Some(root.as_str()) {
            return Err(TaxProfileError::Invalid(
                "This taxpayer is the owner account; the owner PIN is the device lock.".into(),
            ));
        }
        let signed_in_root = tx
            .query_row(
                "SELECT value FROM settings WHERE key = 'taxpayer_sign_in_tin_root'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if signed_in_root.is_some()
            && signed_in_root.as_deref() != Some(root.as_str())
            && signed_in_root != solo_root
        {
            return Err(TaxProfileError::Invalid(
                "A client cannot use this part. Sign in as the owner or the help desk admin."
                    .into(),
            ));
        }
        let taxpayer_exists = tx
            .query_row(
                "SELECT 1 FROM taxpayers WHERE tin_root = ?1",
                [&root],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !taxpayer_exists {
            return Err(TaxProfileError::NotFound(format!(
                "No taxpayer with TIN {}",
                format_tin_root(&root)
            )));
        }
        tx.execute(
            "UPDATE taxpayers SET pin_hash = ?2, updated_at = datetime('now') WHERE tin_root = ?1",
            params![root, pin_hash],
        )?;
        tx.execute(
            "UPDATE profiles
             SET data_json = json_set(data_json, '$.profile_pin_hash', NULL)
             WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1 AND json_valid(data_json)
               AND json_type(data_json, '$.profile_pin_hash') <> 'null'",
            params![root],
        )?;
        tx.execute(
            "DELETE FROM settings WHERE key = 'taxpayer_sign_in_tin_root' AND value = ?1",
            params![root],
        )?;
        if !still_current() {
            return Err(TaxProfileError::Invalid(
                "This device was locked before the client PIN was saved. Unlock it and try again."
                    .into(),
            ));
        }
        tx.commit()?;
        Ok(root)
    }

    /// The client-PIN rehash (accounts-and-lock PLAN §B.1): the stored PIN `matched` (the old SHA-256 value a PIN
    /// just matched) is replaced by `phc` in `taxpayers.pin_hash`, and the branch copies of the root
    /// (`profiles.profile_pin_hash`) are cleared. `matched` is either the taxpayer's own value or, while the taxpayer
    /// has none, a branch copy. Nothing is written when the stored PIN changed meanwhile; answers whether it was.
    pub fn upgrade_client_pin_hash(
        &self,
        tin_root: &str,
        matched: &str,
        phc: &str,
    ) -> Result<bool> {
        let root = parse_tin_root(tin_root)?;
        let tx = self.conn.unchecked_transaction()?;
        let updated = tx.execute(
            "UPDATE taxpayers SET pin_hash = ?3, updated_at = datetime('now')
             WHERE tin_root = ?1
               AND (pin_hash = ?2
                    OR (pin_hash IS NULL AND EXISTS (
                        SELECT 1 FROM profiles p
                        WHERE length(p.tin) >= 9 AND substr(p.tin, 1, 9) = ?1
                          AND json_valid(p.data_json)
                          AND json_extract(p.data_json, '$.profile_pin_hash') = ?2)))",
            params![root, matched, phc],
        )?;
        if updated == 1 {
            tx.execute(
                "UPDATE profiles
                 SET data_json = json_set(data_json, '$.profile_pin_hash', NULL)
                 WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1 AND json_valid(data_json)
                   AND json_type(data_json, '$.profile_pin_hash') <> 'null'",
                params![root],
            )?;
        }
        tx.commit()?;
        Ok(updated == 1)
    }

    /// Set (`Some`) or clear (`None`) the taxpayer's authenticator secret.
    pub fn set_taxpayer_totp_secret(&self, tin_root: &str, secret: Option<&str>) -> Result<()> {
        self.set_taxpayer_credential(tin_root, "totp_secret", secret)
    }

    fn set_taxpayer_credential(
        &self,
        tin_root: &str,
        column: &'static str,
        value: Option<&str>,
    ) -> Result<()> {
        let root = parse_tin_root(tin_root)?;
        let updated = self.conn.execute(
            &format!(
                "UPDATE taxpayers SET {column} = ?2, updated_at = datetime('now')
                 WHERE tin_root = ?1"
            ),
            params![root, value],
        )?;
        if updated == 0 {
            return Err(TaxProfileError::NotFound(format!(
                "No taxpayer with TIN {}",
                format_tin_root(&root)
            )));
        }
        Ok(())
    }

    /// Archive or unarchive a taxpayer: the `is_archived` flag of every
    /// branch profile. Only that key of `data_json` is edited.
    pub fn set_taxpayer_archived(&self, tin_root: &str, archived: bool) -> Result<()> {
        let root = parse_tin_root(tin_root)?;
        if load_taxpayer(&self.conn, &root)?.is_none() {
            return Err(TaxProfileError::NotFound(format!(
                "No taxpayer with TIN {}",
                format_tin_root(&root)
            )));
        }
        self.conn.execute(
            "UPDATE profiles
             SET data_json = json_set(data_json, '$.is_archived', json(?2))
             WHERE length(tin) >= 9 AND substr(tin, 1, 9) = ?1 AND json_valid(data_json)",
            params![root, if archived { "true" } else { "false" }],
        )?;
        Ok(())
    }

    /// Delete a taxpayer and every branch in one transaction. The root
    /// stays recorded on this device so an account sync never recreates it;
    /// creating the TIN again on this device clears that record. The TIN
    /// itself stays on the Buwiz account.
    pub fn delete_taxpayer(&self, tin_root: &str) -> Result<()> {
        let root = parse_tin_root(tin_root)?;
        if load_taxpayer(&self.conn, &root)?.is_none() {
            return Err(TaxProfileError::NotFound(format!(
                "No taxpayer with TIN {}",
                format_tin_root(&root)
            )));
        }
        let tins: Vec<String> = load_branch_rows(&self.conn, &root)?
            .into_iter()
            .map(|row| row.tin)
            .collect();
        for tin in &tins {
            if self.get_profile_calendar_link(tin)?.is_some() {
                return Err(TaxProfileError::Conflict(
                    "Delete or unlink the profile's Google Calendar before deleting the profile"
                        .to_string(),
                ));
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        for tin in &tins {
            super::profiles::delete_profile_rows(&tx, tin)?;
        }
        tx.execute("DELETE FROM taxpayers WHERE tin_root = ?1", [&root])?;
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, '1')",
            [deleted_taxpayer_root_key(&root)],
        )?;
        sync_taxpayer_rows(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Close the one-time D11 grouping review. Names are not changed.
    pub fn resolve_taxpayer_grouping_review(&self, tin_root: &str) -> Result<()> {
        let root = parse_tin_root(tin_root)?;
        let mut data = load_taxpayer_data(&self.conn, &root)?;
        if let Some(review) = data.grouping_review.as_mut()
            && review.resolved_at.is_none()
        {
            review.resolved_at = Some(chrono::Utc::now().to_rfc3339());
            self.conn.execute(
                "UPDATE taxpayers SET data_json = ?2, updated_at = datetime('now')
                 WHERE tin_root = ?1",
                params![root, serde_json::to_string(&data)?],
            )?;
        }
        Ok(())
    }

    /// The profile row that owns the taxpayer-level settings of `tin`'s
    /// taxpayer (D12: Email, Security, Export, Calendar): the head office, or
    /// `tin` itself when the root has no head office.
    pub fn taxpayer_settings_tin(&self, tin: &str) -> Result<String> {
        let rows = load_branch_rows(&self.conn, &root_of(tin)?)?;
        if !rows.iter().any(|row| row.tin == tin) {
            return Err(TaxProfileError::NotFound(format!(
                "No branch with TIN {tin}"
            )));
        }
        Ok(head_office(&rows).map_or_else(|| tin.to_string(), |head| head.tin.clone()))
    }

    // =====================================================================
    // Branches
    // =====================================================================

    pub fn get_branch(&self, tin: &str) -> Result<Option<ResolvedBranch>> {
        let rows = load_branch_rows(&self.conn, &root_of(tin)?)?;
        let head = head_office(&rows);
        Ok(rows
            .iter()
            .find(|row| row.tin == tin)
            .map(|row| resolve_branch(row, head)))
    }

    /// The next unused 5-digit code after the highest one under the root. A
    /// suggestion only: the user picks the code BIR registered.
    pub fn suggest_next_branch_code(&self, tin_root: &str) -> Result<String> {
        let root = parse_tin_root(tin_root)?;
        let highest = load_branch_rows(&self.conn, &root)?
            .iter()
            .filter_map(|row| row.code().parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        Ok(format!("{:05}", (highest + 1).min(99_999)))
    }

    /// Create a branch under an existing taxpayer. Fields not listed inherit
    /// from the head office. Creating `00000` is allowed only for a root that
    /// has no head office yet, and then every field must be given.
    pub fn create_branch(&self, tin_root: &str, new: NewBranch) -> Result<ResolvedBranch> {
        let root = parse_tin_root(tin_root)?;
        if new.branch_code.len() != 5 {
            return Err(TaxProfileError::Invalid(format!(
                "A new branch code is 5 digits; got `{}`",
                new.branch_code
            )));
        }
        let code = normalize_branch_code(&new.branch_code)?;
        let name = non_empty(&new.name, "Branch name")?;
        let tx = self.conn.unchecked_transaction()?;
        let taxpayer = load_taxpayer(&tx, &root)?
            .ok_or_else(|| TaxProfileError::NotFound(format!("No taxpayer {root}")))?;
        let rows = load_branch_rows(&tx, &root)?;
        if rows.iter().any(|row| row.code() == code) {
            return Err(TaxProfileError::Conflict(format!(
                "Taxpayer {root} already has branch {code}"
            )));
        }
        let head_facts = head_office(&rows)
            .filter(|_| !is_head_office_code(&code))
            .map(BranchRow::own_facts);

        let mut facts = BranchFacts::default();
        let mut inherited = BTreeSet::new();
        let mut explicit_inherited = BTreeSet::new();
        for field in BranchField::ALL {
            let setting = new.fields.get(&field);
            if let Some(FieldSetting::Override(value)) = setting {
                facts.set(field, value.clone());
                continue;
            }
            let head = head_facts.as_ref().ok_or_else(|| {
                TaxProfileError::Invalid(format!(
                    "{field:?} needs a value: there is no head office to inherit from"
                ))
            })?;
            facts.set(field, head.get(field).to_string());
            inherited.insert(field);
            if setting == Some(&FieldSetting::Inherit) {
                explicit_inherited.insert(field);
            }
        }
        let tin = format!("{root}{code}");
        clear_deleted_taxpayer_branch(&tx, &root, &code)?;
        let settings = BranchSettings {
            name: Some(name),
            // Creation supplies the display label, but it is not a branch
            // edit, so it cannot by itself be a registered-name write.
            name_edit_pending: false,
            inherited,
            explicit_inherited,
            tax_years: BTreeSet::new(),
        };
        tx.execute(
            "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
            params![
                tin,
                new_profile_json(&taxpayer, &root, &code, &facts)?,
                serde_json::to_string(&settings)?
            ],
        )?;
        tx.commit()?;
        self.get_branch(&tin)?
            .ok_or_else(|| TaxProfileError::NotFound(tin))
    }

    /// Rename a branch and set fields to inherit or override (D2). Head-office
    /// changes flow to every branch that inherits the field.
    pub fn update_branch(&self, tin: &str, update: BranchUpdate) -> Result<ResolvedBranch> {
        let root = root_of(tin)?;
        let tx = self.conn.unchecked_transaction()?;
        let rows = load_branch_rows(&tx, &root)?;
        let row = rows
            .iter()
            .find(|row| row.tin == tin)
            .ok_or_else(|| TaxProfileError::NotFound(format!("No branch with TIN {tin}")))?;
        let head = head_office(&rows);
        let is_head_office = head.is_some_and(|head| head.id == row.id);
        let head_facts = head.filter(|_| !is_head_office).map(BranchRow::own_facts);

        let mut settings = row.settings.clone();
        if let Some(name) = &update.name {
            let name = non_empty(name, "Branch name")?;
            let current = row
                .settings
                .name
                .clone()
                .unwrap_or_else(|| default_branch_name(&row.code()));
            // Branch edit forms post the visible name with every save. Only a
            // different one is a name the person changed; rewriting the same
            // visible name must not manufacture a rename for the account.
            if name != current {
                settings.name = Some(name);
                settings.name_edit_pending = true;
            }
        }
        let mut writes = Vec::new();
        for (field, setting) in &update.fields {
            match setting {
                FieldSetting::Override(value) => {
                    settings.inherited.remove(field);
                    settings.explicit_inherited.remove(field);
                    writes.push((profile_key(*field), Value::from(value.clone())));
                }
                FieldSetting::Inherit => {
                    let head = head_facts.as_ref().ok_or_else(|| {
                        TaxProfileError::Invalid(if is_head_office {
                            "The head office cannot inherit".to_string()
                        } else {
                            "There is no head office to inherit from".to_string()
                        })
                    })?;
                    // Re-saving an already inherited field is not a new
                    // Inherit choice: an inferred field stays inferred, while
                    // switching back from an override is explicit.
                    let was_inherited = settings.inherited.contains(field);
                    settings.inherited.insert(*field);
                    if !was_inherited {
                        settings.explicit_inherited.insert(*field);
                    }
                    writes.push((profile_key(*field), Value::from(head.get(*field))));
                }
            }
        }
        write_profile_keys(&tx, tin, &writes)?;
        if settings != row.settings {
            tx.execute(
                "UPDATE profiles SET branch_json = ?2 WHERE tin = ?1",
                params![tin, serde_json::to_string(&settings)?],
            )?;
        }
        if is_head_office {
            refresh_inherited_caches(&tx, &root)?;
        }
        tx.commit()?;
        self.get_branch(tin)?
            .ok_or_else(|| TaxProfileError::NotFound(tin.to_string()))
    }

    // =====================================================================
    // Yearly forms (D5, D9) — `per_year_forms`, manual source only
    // =====================================================================

    /// Make `form_codes` the forms this branch files in `year`, and record
    /// `year` as one of the branch's tax years. Read the list back with
    /// [`Database::active_form_codes_for_year`].
    pub fn set_yearly_forms<S: AsRef<str>>(
        &self,
        tin: &str,
        year: u16,
        form_codes: &[S],
    ) -> Result<PerYearFormsSet> {
        check_tax_year(year)?;
        branch_exists(&self.conn, tin)?;
        let codes = canonical_codes(form_codes)?;
        let tx = self.conn.unchecked_transaction()?;
        let set = replace_yearly_forms(&tx, tin, year, &codes)?;
        record_tax_year(&tx, tin, year)?;
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        Ok(set)
    }

    pub fn clear_yearly_forms(&self, tin: &str, year: u16) -> Result<PerYearFormsSet> {
        self.set_yearly_forms::<&str>(tin, year, &[])
    }

    /// D9 "Copy 2026 forms to 2027?": add `from_year`'s forms to `to_year`.
    pub fn copy_yearly_forms(
        &self,
        tin: &str,
        from_year: u16,
        to_year: u16,
    ) -> Result<PerYearFormsSet> {
        check_tax_year(to_year)?;
        let source = self.active_form_codes_for_year(tin, from_year)?;
        if source.is_empty() {
            return Err(TaxProfileError::NotFound(format!(
                "Branch {tin} has no forms in {from_year} to copy"
            )));
        }
        let mut codes = self.active_form_codes_for_year(tin, to_year)?;
        codes.extend(source);
        self.set_yearly_forms(tin, to_year, &codes)
    }

    // =====================================================================
    // Tax years per branch
    // =====================================================================

    /// The branch's tax years, oldest first. A year added with no forms is
    /// listed too.
    pub fn list_tax_years(&self, tin: &str) -> Result<Vec<u16>> {
        Ok(query_tax_years(&self.conn, tin)?.into_iter().collect())
    }

    /// Add `year` to the branch. With `copy_forms`, the forms list of the
    /// branch's latest existing year is copied (templates are per branch and
    /// amounts never copy, so nothing else moves).
    pub fn add_tax_year(&self, tin: &str, year: u16, copy_forms: bool) -> Result<AddedTaxYear> {
        check_tax_year(year)?;
        let tx = self.conn.unchecked_transaction()?;
        let years = query_tax_years(&tx, tin)?;
        if years.contains(&year) {
            return Err(TaxProfileError::Conflict(format!(
                "This branch already has tax year {year}."
            )));
        }
        let copied_from = years.last().copied().filter(|_| copy_forms);
        let codes: BTreeSet<String> = match copied_from {
            Some(source) => canonical_codes(active_codes(&tx, tin, source)?)?,
            None => BTreeSet::new(),
        };
        if !codes.is_empty() {
            replace_yearly_forms(&tx, tin, year, &codes)?;
        }
        record_tax_year(&tx, tin, year)?;
        // Decision 5: a new year starts from the facts of the year before
        // it (its forms only when asked): the nearest EARLIER year the
        // branch has, never a later one, so adding 2024 to a branch that has
        // 2026 does not give 2024 the facts of 2026. The election is chosen
        // each year.
        if read_year_facts(&tx, tin, year)?.is_none()
            && let Some(facts) = years
                .iter()
                .rev()
                .find(|have| **have < year)
                .map(|earlier| read_year_facts(&tx, tin, *earlier))
                .transpose()?
                .flatten()
        {
            write_year_facts(&tx, tin, year, &facts.carried_to_next_year())?;
        }
        let forms = active_codes(&tx, tin, year)?;
        tx.commit()?;
        if !forms.is_empty() {
            let _ = self.request_google_calendar_sync();
        }
        Ok(AddedTaxYear {
            year,
            copied_from,
            forms,
        })
    }

    // =====================================================================
    // Year facts (decisions 4-7)
    // =====================================================================

    /// The branch's stored facts record for `year`, if it has one.
    pub fn year_facts(&self, tin: &str, year: u16) -> Result<Option<YearFacts>> {
        branch_exists(&self.conn, tin)?;
        Ok(read_year_facts(&self.conn, tin, year)?)
    }

    /// The branch's effective facts for `year`: the head office's income
    /// type, election and EOPT tier, the branch's own other facts.
    pub fn effective_year_facts(&self, tin: &str, year: u16) -> Result<EffectiveYearFacts> {
        branch_exists(&self.conn, tin)?;
        Ok(effective_year_facts_on(&self.conn, tin, year)?)
    }

    /// The Tax profile page's view of the branch's year: the effective
    /// facts, who holds each, which of the year's forms read it, what is
    /// not set, and the election lock.
    pub fn year_facts_view(&self, tin: &str, year: u16) -> Result<YearFactsView> {
        branch_exists(&self.conn, tin)?;
        let effective = effective_year_facts_on(&self.conn, tin, year)?;
        let forms: Vec<String> = canonical_codes(active_codes(&self.conn, tin, year)?)?
            .into_iter()
            .collect();
        let taxpayer = load_taxpayer(&self.conn, &root_of(tin)?)?;
        let birth_date = taxpayer.as_ref().and_then(|t| t.birth_date);
        let individual = taxpayer
            .as_ref()
            .is_some_and(|t| t.taxpayer_type == TaxpayerType::Individual);
        let locked = election_locked_on(&self.conn, tin, year)?;
        let mut view = YearFactsView::new(&effective, &forms, birth_date, locked);
        // A fact nobody can answer for this taxpayer is not "not set": a
        // birth date and an income type are an individual's, and only a
        // self-employed or mixed-income individual chooses 8% or graduated.
        let chooses_a_rate = individual
            && matches!(
                view.facts.tax_classification,
                Some(
                    crate::profile::TaxClassification::SelfEmployed
                        | crate::profile::TaxClassification::MixedIncome
                )
            );
        view.not_set.retain(|fact| match fact {
            crate::tax_profile::Fact::BirthDate | crate::tax_profile::Fact::TaxClassification => {
                individual
            }
            crate::tax_profile::Fact::IncomeTaxElection => chooses_a_rate,
            _ => true,
        });
        Ok(view)
    }

    /// The tax types the branch's forms list for `year` gives (decision 2).
    pub fn tax_types_for_year(&self, tin: &str, year: u16) -> Result<Vec<TaxTypeChip>> {
        branch_exists(&self.conn, tin)?;
        Ok(crate::tax_profile::tax_types_for_year(active_codes(
            &self.conn, tin, year,
        )?))
    }

    /// Whether the year's 8% or graduated choice can no longer change
    /// (decision 7).
    pub fn income_tax_election_locked(&self, tin: &str, year: u16) -> Result<bool> {
        Ok(election_locked_on(&self.conn, tin, year)?)
    }

    /// Set the facts `patch` names for `year`. Head-office facts go to the
    /// head office's record whichever branch `tin` names; the others to
    /// `tin`'s own. A year without a record starts from its seed (the
    /// latest earlier record, else the flat profile). Refuses, unwritten, a
    /// change to a locked election. Does not save the profile.
    pub fn set_year_facts(
        &self,
        tin: &str,
        year: u16,
        patch: &YearFactsPatch,
    ) -> Result<EffectiveYearFacts> {
        check_tax_year(year)?;
        branch_exists(&self.conn, tin)?;
        let tx = self.conn.unchecked_transaction()?;
        let current = effective_year_facts_on(&tx, tin, year)?;
        let recorded = current.facts.income_tax_election.as_ref();
        if let Some(election) = &patch.income_tax_election
            && recorded.is_some()
            && !same_choice(recorded, election.as_ref())
            && let Some(refusal) = election_change_refusal_on(&tx, tin, year)?
        {
            return Err(TaxProfileError::Conflict(refusal));
        }
        // An income type that chooses no rate cannot stand beside a recorded
        // 8% or graduated choice. While the choice may still change it goes
        // with the income type; once a return carries it, the income type
        // cannot move to one that has no such choice.
        let drops_choice = matches!(
            &patch.tax_classification,
            Some(new) if recorded.is_some()
                && patch.income_tax_election.is_none()
                && !chooses_a_rate(new.as_ref())
        );
        if drops_choice && let Some(refusal) = election_change_refusal_on(&tx, tin, year)? {
            return Err(TaxProfileError::Conflict(format!(
                "The income type for {year} cannot change to one that chooses no rate. {refusal}"
            )));
        }
        let head_tin = current.head_office_tin.clone();
        for (owner, row) in [
            (FactOwner::HeadOffice, &head_tin),
            (FactOwner::Branch, &tin.to_string()),
        ] {
            if !patch.touches(owner) {
                continue;
            }
            let mut facts = ensure_year_facts(&tx, row, year)?;
            facts.apply(patch, owner);
            if drops_choice && owner == FactOwner::HeadOffice {
                facts.income_tax_election = None;
                facts.election_source = None;
            }
            write_year_facts(&tx, row, year, &facts)?;
        }
        let effective = effective_year_facts_on(&tx, tin, year)?;
        tx.commit()?;
        Ok(effective)
    }

    // =====================================================================
    // Moving a taxpayer to a new TIN root
    // =====================================================================

    /// Move the taxpayer at `old_root` and everything under it to `new_root`
    /// in one transaction: the taxpayer row, every branch profile, and every
    /// full-TIN-keyed row (returns, yearly forms, templates, submissions,
    /// receipts, legacy filed returns, amendment snapshots, penalties, alerts,
    /// data providers, calendar link/events, per-TIN settings keys).
    ///
    /// - Same root: no-op.
    /// - `new_root` held by another taxpayer: `Conflict` naming it.
    /// - A return under the taxpayer is Queued: `Conflict`, nothing moves.
    /// - Editable Draft returns get the `tin` inside their data rewritten.
    ///   Filed (Submitted / Confirmed / Paid) returns, receipts, submissions
    ///   and snapshots move only their key; their content keeps the TIN they
    ///   were filed under.
    /// - Confirmed COR / manual profile versions (`profile_versions` inside
    ///   the profile) are a read-only archive and are not modified.
    pub fn move_taxpayer_tin(
        &self,
        old_root: &str,
        new_root: &str,
    ) -> Result<TaxpayerWithBranches> {
        let old = parse_tin_root(old_root)?;
        let new = parse_tin_root(new_root)?;
        reject_reserved_tin_root(&new)?;
        if load_taxpayer(&self.conn, &old)?.is_none() {
            return Err(TaxProfileError::NotFound(format!(
                "No taxpayer with TIN {}",
                format_tin_root(&old)
            )));
        }
        if old == new {
            return self
                .get_taxpayer(&old)?
                .ok_or_else(|| TaxProfileError::NotFound(old));
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;

        if let Some(holder) = holder_of_root(&tx, &new)? {
            return Err(TaxProfileError::Conflict(format!(
                "TIN {} is already used by {holder}",
                format_tin_root(&new)
            )));
        }
        let mv = KeyMove::Root {
            old: old.clone(),
            new: new.clone(),
        };
        ensure_target_is_free(&tx, &mv, &format_tin_root(&new))?;
        ensure_nothing_queued(&tx, &mv, "TIN")?;

        // Taxpayer row (primary key).
        tx.execute(
            "UPDATE taxpayers SET tin_root = ?2, updated_at = datetime('now') WHERE tin_root = ?1",
            params![old, new],
        )?;

        // Branch profiles: the key and the top-level `tin` record. Apart from
        // the lent account facts called out below, nothing else in `data_json`
        // (COR versions included) is touched.
        for row in load_branch_rows(&tx, &old)? {
            let new_tin = format!("{new}{}", &row.tin[9..]);
            // `json_set` edits only the three segments in place; COR versions
            // stay as they were. The old row's lent address and copy do not
            // move: they belong to the old TIN's account row, and the next
            // account read fills the new row's own.
            let has_tin_record = row.data.get("tin").is_some_and(Value::is_object);
            tx.execute(
                "UPDATE profiles
                 SET tin = ?2,
                     data_json = json_remove(CASE WHEN ?6 THEN json_set(data_json,
                         '$.tin.segment1', ?3, '$.tin.segment2', ?4, '$.tin.segment3', ?5)
                       ELSE data_json END, '$.confirmation_email', '$.copy')
                 WHERE id = ?1",
                params![
                    row.id,
                    new_tin,
                    &new[0..3],
                    &new[3..6],
                    &new[6..9],
                    has_tin_record
                ],
            )?;
        }

        move_keyed_rows(&tx, &mv)?;

        sync_taxpayer_rows(&tx)?;
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        self.get_taxpayer(&new)?
            .ok_or_else(|| TaxProfileError::NotFound(new))
    }

    /// Change one branch's code in place (the right panel's pencil). A
    /// branch is its full TIN, so this re-keys that branch's rows exactly as
    /// [`Database::move_taxpayer_tin`] does for a whole taxpayer, with the
    /// same Queued, filed-history and COR rules, in one transaction.
    pub fn move_branch_code(&self, tin: &str, new_code: &str) -> Result<ResolvedBranch> {
        let root = root_of(tin)?;
        if new_code.len() != 5 || !new_code.chars().all(|ch| ch.is_ascii_digit()) {
            return Err(TaxProfileError::Invalid(
                "Branch code is 5 digits, like 00001.".to_string(),
            ));
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
        let rows = load_branch_rows(&tx, &root)?;
        let row = rows
            .iter()
            .find(|row| row.tin == tin)
            .ok_or_else(|| TaxProfileError::NotFound(format!("No branch with TIN {tin}")))?;
        if is_head_office_code(&row.code()) {
            return Err(TaxProfileError::Invalid(
                "The head office code 00000 cannot change.".to_string(),
            ));
        }
        if row.code() == new_code {
            drop(tx);
            return self
                .get_branch(tin)?
                .ok_or_else(|| TaxProfileError::NotFound(tin.to_string()));
        }
        if is_head_office_code(new_code) || rows.iter().any(|other| other.code() == new_code) {
            return Err(TaxProfileError::Conflict(format!(
                "Branch {new_code} already exists."
            )));
        }
        let new_tin = format!("{root}{new_code}");
        let mv = KeyMove::Tin {
            old: tin.to_string(),
            new: new_tin.clone(),
        };
        ensure_target_is_free(&tx, &mv, &format!("{}-{new_code}", format_tin_root(&root)))?;
        ensure_nothing_queued(&tx, &mv, "branch code")?;

        // The key and `$.tin.branch`, with the old row's lent account facts
        // cleared; COR versions stay as stored.
        let has_tin_record = row.data.get("tin").is_some_and(Value::is_object);
        tx.execute(
            "UPDATE profiles
             SET tin = ?2,
                 data_json = json_remove(CASE WHEN ?4 THEN json_set(data_json, '$.tin.branch', ?3)
                   ELSE data_json END, '$.confirmation_email', '$.copy')
             WHERE id = ?1",
            params![row.id, new_tin, new_code, has_tin_record],
        )?;
        move_keyed_rows(&tx, &mv)?;
        tx.commit()?;
        let _ = self.request_google_calendar_sync();
        self.get_branch(&new_tin)?
            .ok_or_else(|| TaxProfileError::NotFound(new_tin))
    }

    // =====================================================================
    // Templates (D6, D7; owner's decisions 9 to 11)
    // =====================================================================

    pub fn get_form_template(&self, tin: &str, form_code: &str) -> Result<Option<FormTemplate>> {
        query_template(&self.conn, tin, &canonical_form_code(form_code))
    }

    pub fn list_form_templates(&self, tin: &str) -> Result<Vec<FormTemplate>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, tin, form_code, fields_json, source, created_at, updated_at
             FROM form_templates WHERE tin = ?1 ORDER BY form_code",
        )?;
        let rows = stmt.query_map([tin], |row| {
            Ok(TemplateRow {
                id: row.get(0)?,
                tin: row.get(1)?,
                form_code: row.get(2)?,
                fields_json: row.get(3)?,
                source: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.map(|row| row?.into_template()).collect()
    }

    /// Create / Update (the Templates tab): snapshot this branch's latest
    /// return of `form_code` (the latest period of any year; of one period a
    /// filed return over a draft), see [`Self::snapshot_template_from_return`].
    pub fn snapshot_template_from_latest_return(
        &self,
        tin: &str,
        form_code: &str,
    ) -> Result<FormTemplate> {
        let form_code = canonical_form_code(form_code);
        branch_exists(&self.conn, tin)?;
        template_form(&form_code)?;
        let latest = self.previous_return(tin, &form_code, u16::MAX, u32::MAX)?;
        let draft_id = latest.map(|found| found.id).ok_or_else(|| {
            TaxProfileError::NotFound(format!(
                "Open and save a {form_code} return first. The template starts from its answers."
            ))
        })?;
        self.snapshot_template_from_return(draft_id)
    }

    /// "Use as template" on one return (any status), and the tab's Update:
    /// the branch's template for the form pins the answers of that return
    /// that carry ([`crate::forms::agent::carry`]) and keeps every "Stop
    /// here" switch it held. Works for every form.
    pub fn snapshot_template_from_return(&self, draft_id: i64) -> Result<FormTemplate> {
        let row = load_return(&self.conn, draft_id)?;
        branch_exists(&self.conn, &row.tin)?;
        let form_code = canonical_form_code(&row.form_code);
        let kind = template_form(&form_code)?;
        let draft: Value = serde_json::from_str(&row.data_json)?;
        let answers = snapshot_answers(kind, &draft);
        // A dry run is no filed return: its template is recorded as taken from a return that was not filed, the
        // kind a Draft's or a Queued return's template already has. No new stored kind: an older build reads it.
        let status = super::drafts::filing_status_from_db(&row.status);
        let dry_run = crate::forms::dry_run::json_marks_dry_run(&draft);
        let source = match status {
            FilingStatus::Submitted if dry_run => TemplateSource::Return { draft_id },
            FilingStatus::Submitted | FilingStatus::Confirmed | FilingStatus::Paid => {
                TemplateSource::Filed { draft_id }
            }
            FilingStatus::Draft | FilingStatus::Queued => TemplateSource::Return { draft_id },
        };
        let tx = self.conn.unchecked_transaction()?;
        let existing = query_template(&tx, &row.tin, &form_code)?;
        let fields = updated_fields(
            &existing
                .as_ref()
                .map(|template| template.fields.clone())
                .unwrap_or_default(),
            &answers,
        );
        validate_template_fields(&form_code, &fields, &source)?;
        write_template(
            &tx,
            &row.tin,
            &form_code,
            &fields,
            &source,
            existing.is_some(),
        )?;
        tx.commit()?;
        self.get_form_template(&row.tin, &form_code)?
            .ok_or_else(|| TaxProfileError::NotFound(form_code))
    }

    /// "Stop here" on the form page (interface I-2): `on` true makes box
    /// `key` always a stop, false never a stop, `None` back to automatic.
    /// Creates the branch's template for the form when it has none; works
    /// for every form; a pinned box can be a stop too. A radio is switched
    /// as its item. Returns the template's switches.
    pub fn set_template_stop(
        &self,
        tin: &str,
        form_code: &str,
        key: &str,
        on: Option<bool>,
    ) -> Result<BTreeMap<String, bool>> {
        let form_code = canonical_form_code(form_code);
        let kind = template_form(&form_code)?;
        let key = carry::answer_key(kind, key);
        if !carry::is_stoppable(kind, &key) {
            return Err(TaxProfileError::Invalid(format!(
                "`{key}` cannot be a stop on {form_code}: it is computed or filled from the profile"
            )));
        }
        branch_exists(&self.conn, tin)?;
        let tx = self.conn.unchecked_transaction()?;
        let existing = query_template(&tx, tin, &form_code)?;
        if existing.is_none() && on.is_none() {
            return Ok(BTreeMap::new());
        }
        let mut fields = existing
            .as_ref()
            .map(|template| template.fields.clone())
            .unwrap_or_default();
        let pinned = match fields.get(&key) {
            Some(TemplateField::Kept { value, .. }) => Some(value.clone()),
            _ => None,
        };
        match TemplateField::from_parts(pinned, on) {
            Some(field) => fields.insert(key, field),
            None => fields.remove(&key),
        };
        let source = existing
            .as_ref()
            .map_or(TemplateSource::Blank, |template| template.source.clone());
        validate_template_fields(&form_code, &fields, &source)?;
        write_template(&tx, tin, &form_code, &fields, &source, existing.is_some())?;
        tx.commit()?;
        Ok(self
            .get_form_template(tin, &form_code)?
            .map(|template| template.stop_edits())
            .unwrap_or_default())
    }

    /// Returns whether a template was deleted.
    pub fn delete_form_template(&self, tin: &str, form_code: &str) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM form_templates WHERE tin = ?1 AND form_code = ?2",
            params![tin, canonical_form_code(form_code)],
        )? > 0)
    }

    /// D16 bulk copy of `from_tin`'s templates to `to_tin`, as independent
    /// copies (D6). `year` is the target year whose form list decides whether
    /// a form is "missing at target". All or nothing.
    pub fn copy_form_templates<S: AsRef<str>>(
        &self,
        from_tin: &str,
        form_codes: &[S],
        to_tin: &str,
        year: u16,
        on_conflict: TemplateConflictPolicy,
        on_missing_form: MissingFormPolicy,
    ) -> Result<BulkCopyReport> {
        if from_tin == to_tin {
            return Err(TaxProfileError::Invalid(
                "Copy templates to a different branch".to_string(),
            ));
        }
        branch_exists(&self.conn, to_tin)?;
        let codes = canonical_codes(form_codes)?;
        let tx = self.conn.unchecked_transaction()?;
        let mut report = BulkCopyReport::default();
        let mut target_forms: BTreeSet<String> =
            super::forms_set::query_per_year_forms(&tx, to_tin, year)?
                .active_form_codes()
                .into_iter()
                .map(|code| canonical_form_code(&code))
                .collect();
        let source_tag = TemplateSource::Copy {
            from_tin: from_tin.to_string(),
        };

        for code in &codes {
            let template = query_template(&tx, from_tin, code)?.ok_or_else(|| {
                TaxProfileError::NotFound(format!("Branch {from_tin} has no {code} template"))
            })?;
            validate_template_fields(code, &template.fields, &source_tag)?;

            if !target_forms.contains(code) {
                match on_missing_form {
                    MissingFormPolicy::Skip => {
                        report.skipped_missing_form.push(code.clone());
                        continue;
                    }
                    MissingFormPolicy::AddForm => {
                        target_forms.insert(code.clone());
                        report.forms_added.push(code.clone());
                    }
                }
            }

            if query_template(&tx, to_tin, code)?.is_some() {
                match on_conflict {
                    TemplateConflictPolicy::Skip => {
                        report.skipped_existing.push(code.clone());
                        continue;
                    }
                    TemplateConflictPolicy::Replace => {
                        tx.execute(
                            "UPDATE form_templates
                             SET fields_json = ?3, source = ?4, updated_at = datetime('now')
                             WHERE tin = ?1 AND form_code = ?2",
                            params![
                                to_tin,
                                code,
                                serde_json::to_string(&template.fields)?,
                                source_tag.to_db()
                            ],
                        )?;
                        report.replaced.push(code.clone());
                    }
                }
            } else {
                insert_template(&tx, to_tin, code, &template.fields, &source_tag)?;
                report.copied.push(code.clone());
            }
        }

        if !report.forms_added.is_empty() {
            replace_yearly_forms(&tx, to_tin, year, &target_forms)?;
        }
        tx.commit()?;
        if !report.forms_added.is_empty() {
            let _ = self.request_google_calendar_sync();
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tax_profile::ResolvedField;
    use serde_json::json;

    const ROOT: &str = "123456789";
    const HEAD: &str = "12345678900000";

    fn facts(rdo: &str, address: &str) -> BranchFacts {
        BranchFacts {
            rdo_code: rdo.into(),
            registered_address: address.into(),
            zip_code: "1100".into(),
            phone: "09170000000".into(),
            email: "head@example.com".into(),
        }
    }

    fn db_with_taxpayer(taxpayer_type: TaxpayerType) -> Database {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.create_taxpayer(NewTaxpayer {
            tin_root: "123-456-789".into(),
            name: "Juan Dela Cruz".into(),
            taxpayer_type,
            birth_date: None,
            head_office: facts("039", "Quezon City"),
        })
        .unwrap();
        db
    }

    #[test]
    fn clearing_the_account_line_of_business_clears_every_year_that_carries_one() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        for year in [2023, 2025] {
            let mut facts = YearFacts::default();
            facts.line_of_business = Some(format!("Shop {year}"));
            write_year_facts(&db.conn, HEAD, year, &facts).unwrap();
        }
        write_account_line_of_business_on(&db.conn, HEAD, None).unwrap();
        for year in [2023, 2025] {
            assert_eq!(
                ensure_year_facts(&db.conn, HEAD, year)
                    .unwrap()
                    .line_of_business,
                None,
                "year {year} must not become effective again"
            );
        }
    }

    #[test]
    fn the_help_desk_admin_root_can_never_be_a_taxpayer() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let created = db.create_taxpayer(NewTaxpayer {
            tin_root: "000-000-000".into(),
            name: "Help desk".into(),
            taxpayer_type: TaxpayerType::Individual,
            birth_date: None,
            head_office: facts("039", "Quezon City"),
        });
        assert_eq!(
            created.unwrap_err().to_string(),
            "TIN 000-000-000 is reserved for the help desk admin."
        );
        let moved = db.move_taxpayer_tin(ROOT, "000000000");
        assert_eq!(
            moved.unwrap_err().to_string(),
            "TIN 000-000-000 is reserved for the help desk admin."
        );
        assert!(db.get_taxpayer(ROOT).unwrap().is_some());
    }

    #[test]
    fn credentials_are_stored_once_on_the_taxpayer_and_follow_a_tin_move() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        add_branch(&db, "00001", &[]);
        assert_eq!(
            db.taxpayer_credentials(ROOT).unwrap(),
            TaxpayerCredentials::default()
        );
        db.set_taxpayer_pin_hash(ROOT, Some("hash")).unwrap();
        db.set_taxpayer_totp_secret(ROOT, Some("SECRET")).unwrap();
        for branch in db.get_taxpayer(ROOT).unwrap().unwrap().branches {
            let profile = db.get_profile(&branch.tin).unwrap().unwrap();
            assert_eq!(profile.profile_pin_hash, None);
            assert_eq!(profile.totp_secret, None);
        }
        db.move_taxpayer_tin(ROOT, "987654321").unwrap();
        let moved = db.taxpayer_credentials("987654321").unwrap();
        assert_eq!(moved.pin_hash.as_deref(), Some("hash"));
        assert_eq!(moved.totp_secret.as_deref(), Some("SECRET"));
        db.set_taxpayer_pin_hash("987654321", None).unwrap();
        assert_eq!(db.taxpayer_credentials("987654321").unwrap().pin_hash, None);
        assert!(db.set_taxpayer_pin_hash(ROOT, Some("x")).is_err());
    }

    #[test]
    fn archiving_and_deleting_a_taxpayer_covers_every_branch() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(&db, "00001", &[]);
        assert!(!db.get_taxpayer(ROOT).unwrap().unwrap().taxpayer.archived);
        db.set_taxpayer_archived(ROOT, true).unwrap();
        assert!(db.get_taxpayer(ROOT).unwrap().unwrap().taxpayer.archived);
        assert!(db.get_profile(HEAD).unwrap().unwrap().is_archived);
        assert!(db.get_profile(&branch).unwrap().unwrap().is_archived);
        db.set_taxpayer_archived(ROOT, false).unwrap();
        assert!(!db.get_taxpayer(ROOT).unwrap().unwrap().taxpayer.archived);
        assert!(!db.get_profile(&branch).unwrap().unwrap().is_archived);

        db.delete_taxpayer(ROOT).unwrap();
        assert!(db.get_taxpayer(ROOT).unwrap().is_none());
        assert!(db.get_profile(HEAD).unwrap().is_none());
        assert!(db.get_profile(&branch).unwrap().is_none());
        assert!(db.delete_taxpayer(ROOT).is_err());
    }

    fn add_branch(db: &Database, code: &str, fields: &[(BranchField, FieldSetting)]) -> String {
        db.create_branch(
            ROOT,
            NewBranch {
                branch_code: code.into(),
                name: format!("Store {code}"),
                fields: fields.iter().cloned().collect(),
            },
        )
        .unwrap()
        .tin
    }

    fn override_rdo(value: &str) -> BTreeMap<BranchField, FieldSetting> {
        BTreeMap::from([(BranchField::RdoCode, FieldSetting::Override(value.into()))])
    }

    #[test]
    fn branch_inherits_head_office_until_overridden() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(
            &db,
            "00001",
            &[(
                BranchField::RegisteredAddress,
                FieldSetting::Override("Makati".into()),
            )],
        );

        db.update_branch(
            HEAD,
            BranchUpdate {
                fields: override_rdo("040"),
                ..BranchUpdate::default()
            },
        )
        .unwrap();
        let resolved = db.get_branch(&branch).unwrap().unwrap();
        assert_eq!(resolved.branch_code, "00001");
        assert_eq!(resolved.name, "Store 00001");
        assert_eq!(
            resolved.facts[&BranchField::RdoCode],
            ResolvedField {
                value: "040".into(),
                inherited: true
            }
        );
        assert_eq!(
            resolved.facts[&BranchField::RegisteredAddress],
            ResolvedField {
                value: "Makati".into(),
                inherited: false
            }
        );
        // Legacy readers of the branch profile see the inherited value too.
        assert_eq!(db.get_profile(&branch).unwrap().unwrap().rdo_code, "040");

        // Override, then go back to "Same as head office".
        db.update_branch(
            &branch,
            BranchUpdate {
                fields: override_rdo("050"),
                ..BranchUpdate::default()
            },
        )
        .unwrap();
        db.update_branch(
            HEAD,
            BranchUpdate {
                fields: override_rdo("041"),
                ..BranchUpdate::default()
            },
        )
        .unwrap();
        assert_eq!(
            db.get_branch(&branch)
                .unwrap()
                .unwrap()
                .value(BranchField::RdoCode),
            "050"
        );
        let back = db
            .update_branch(
                &branch,
                BranchUpdate {
                    fields: BTreeMap::from([(BranchField::RdoCode, FieldSetting::Inherit)]),
                    ..BranchUpdate::default()
                },
            )
            .unwrap();
        assert_eq!(back.facts[&BranchField::RdoCode].value, "041");
        assert!(back.facts[&BranchField::RdoCode].inherited);

        let head_inherit = db.update_branch(
            HEAD,
            BranchUpdate {
                fields: BTreeMap::from([(BranchField::Email, FieldSetting::Inherit)]),
                ..BranchUpdate::default()
            },
        );
        assert!(matches!(head_inherit, Err(TaxProfileError::Invalid(_))));
    }

    #[test]
    fn an_unchanged_branch_name_does_not_become_an_explicit_rename() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(&db, "00001", &[]);
        db.connection()
            .execute(
                "UPDATE profiles SET branch_json = NULL WHERE tin = ?1",
                [&branch],
            )
            .unwrap();
        assert_eq!(
            db.get_branch(&branch).unwrap().unwrap().name,
            "Branch 00001"
        );

        db.update_branch(
            &branch,
            BranchUpdate {
                name: Some("Branch 00001".into()),
                fields: BTreeMap::new(),
            },
        )
        .unwrap();

        assert_eq!(
            branch_settings_name_on(db.connection(), &branch).unwrap(),
            None,
            "a branch form saving its unchanged visible name is not a rename"
        );
    }

    #[test]
    fn taxpayer_facts_apply_to_every_branch_and_settings_resolve_to_head_office() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(&db, "00001", &[]);

        let updated = db
            .update_taxpayer(
                ROOT,
                TaxpayerUpdate {
                    name: Some("Juan P. Dela Cruz".into()),
                    taxpayer_type: Some(TaxpayerType::Corporation),
                    ..TaxpayerUpdate::default()
                },
            )
            .unwrap();
        assert_eq!(updated.name, "Juan P. Dela Cruz");
        for tin in [HEAD, branch.as_str()] {
            let profile = db.get_profile(tin).unwrap().unwrap();
            assert_eq!(profile.full_name, "Juan P. Dela Cruz", "{tin}");
            assert_eq!(profile.taxpayer_type, TaxpayerType::Corporation, "{tin}");
        }
        assert_eq!(db.taxpayer_settings_tin(&branch).unwrap(), HEAD);
        assert_eq!(db.taxpayer_settings_tin(HEAD).unwrap(), HEAD);
    }

    #[test]
    fn identity_conflicts_are_rejected() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let again = db.create_taxpayer(NewTaxpayer {
            tin_root: ROOT.into(),
            name: "Someone".into(),
            taxpayer_type: TaxpayerType::Individual,
            birth_date: None,
            head_office: BranchFacts::default(),
        });
        assert!(matches!(again, Err(TaxProfileError::Conflict(_))));

        // A legacy 3-digit `001` branch occupies code 00001.
        let mut legacy = db.get_profile(HEAD).unwrap().unwrap();
        legacy.id = None;
        legacy.tin.branch = "001".into();
        db.save_profile(legacy).unwrap();
        assert_eq!(db.suggest_next_branch_code(ROOT).unwrap(), "00002");
        let clash = db.create_branch(
            ROOT,
            NewBranch {
                branch_code: "00001".into(),
                name: "Dup".into(),
                fields: BTreeMap::new(),
            },
        );
        assert!(matches!(clash, Err(TaxProfileError::Conflict(_))));
    }

    #[test]
    fn legacy_root_without_head_office_can_add_one_but_branches_cannot_inherit_before() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let mut profile: TaxpayerProfile = serde_json::from_value(json!({
            "id": null, "full_name": "Branch Only",
            "tin": {"segment1": "123", "segment2": "456", "segment3": "789", "branch": "00003"},
            "rdo_code": "039", "line_of_business": "", "registered_address": "Pasig",
            "zip_code": "1600", "phone": "", "email": "", "default_form_type": ""
        }))
        .unwrap();
        profile.id = None;
        db.save_profile(profile).unwrap();
        let grouped = db.get_taxpayer(ROOT).unwrap().unwrap();
        assert!(
            grouped
                .taxpayer
                .grouping_review
                .is_some_and(|review| review.missing_head_office)
        );
        db.resolve_taxpayer_grouping_review(ROOT).unwrap();
        let review = db
            .get_taxpayer(ROOT)
            .unwrap()
            .unwrap()
            .taxpayer
            .grouping_review;
        assert!(review.is_some_and(|review| !review.needs_review()));
        assert_eq!(
            db.taxpayer_settings_tin("12345678900003").unwrap(),
            "12345678900003"
        );

        let inheriting = db.create_branch(
            ROOT,
            NewBranch {
                branch_code: "00004".into(),
                name: "Four".into(),
                fields: BTreeMap::new(),
            },
        );
        assert!(matches!(inheriting, Err(TaxProfileError::Invalid(_))));

        let head = db
            .create_branch(
                ROOT,
                NewBranch {
                    branch_code: "00000".into(),
                    name: "Main".into(),
                    fields: BranchField::ALL
                        .into_iter()
                        .map(|field| (field, FieldSetting::Override("x".into())))
                        .collect(),
                },
            )
            .unwrap();
        assert!(head.is_head_office);
    }

    #[test]
    fn yearly_forms_are_manual_and_survive_legacy_profile_saves() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        // A COR-generated entry from the old flow.
        db.save_per_year_forms(
            HEAD,
            2026,
            &PerYearFormsSet::from_codes(2026, ["1701Q"], FormSetSource::ReviewedCor),
        )
        .unwrap();

        db.set_yearly_forms(HEAD, 2026, &["2551Q", "0619E"])
            .unwrap();
        assert_eq!(
            db.active_form_codes_for_year(HEAD, 2026).unwrap(),
            vec!["0619E", "2551Q"]
        );
        let excluded = db.get_per_year_forms(HEAD, 2026).unwrap();
        let excluded = excluded.entry("1701Q").unwrap();
        assert!(!excluded.active);
        assert_eq!(excluded.source, FormSetSource::Manual);

        let profile = db.get_profile(HEAD).unwrap().unwrap();
        db.save_profile(profile).unwrap();
        assert_eq!(
            db.active_form_codes_for_year(HEAD, 2026).unwrap(),
            vec!["0619E", "2551Q"]
        );

        db.clear_yearly_forms(HEAD, 2026).unwrap();
        assert!(
            db.active_form_codes_for_year(HEAD, 2026)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn setups_and_year_copy_add_to_the_list() {
        let db = db_with_taxpayer(TaxpayerType::Corporation);
        db.set_yearly_forms(HEAD, 2026, &["0605"]).unwrap();
        db.apply_setup(HEAD, 2026, "vat_business_corporation", false)
            .unwrap();
        assert_eq!(
            db.active_form_codes_for_year(HEAD, 2026).unwrap(),
            ["0605", "1702Q", "1702RT", "2550Q"],
            "without the user's yes a setup only adds to the list"
        );
        db.apply_setup(HEAD, 2026, "vat_business_corporation", true)
            .unwrap();
        assert_eq!(
            db.active_form_codes_for_year(HEAD, 2026).unwrap(),
            ["1702Q", "1702RT", "2550Q"],
            "with it, a setup that does not add replaces the list"
        );
        db.set_yearly_forms(HEAD, 2026, &["0605"]).unwrap();
        db.apply_setup(HEAD, 2026, "employer", false).unwrap();
        let mut expected = vec!["0605", "1601C", "1604C"];
        assert_eq!(
            db.active_form_codes_for_year(HEAD, 2026).unwrap(),
            expected,
            "Employer adds to the list"
        );

        db.set_yearly_forms(HEAD, 2027, &["2550Q"]).unwrap();
        db.copy_yearly_forms(HEAD, 2026, 2027).unwrap();
        expected.push("2550Q");
        assert_eq!(db.active_form_codes_for_year(HEAD, 2027).unwrap(), expected);
        assert!(matches!(
            db.copy_yearly_forms(HEAD, 2023, 2024),
            Err(TaxProfileError::NotFound(_))
        ));
    }

    /// Insert a filed 2551Q the way the dedicated persistence paths leave it.
    fn insert_return(db: &Database, tin: &str, status: &str) -> i64 {
        let profile = db.get_profile(tin).unwrap().unwrap();
        let mut draft = crate::forms::Form2551QDraft::new_from_profile(&profile, 2026, 1);
        draft.item_13_election = crate::forms::form_2551q::Item13Election::Graduated;
        draft.schedule_1[0].taxable_amount = 150_000.0;
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
                 VALUES (?1, '2551Q', 2026, 1, 'Q1', ?2, ?3)",
                params![tin, status, serde_json::to_string(&draft).unwrap()],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    /// A template taken from a dry run is recorded as taken from a return that
    /// was not filed ("return:<id>"), not "filed"; a real send, a
    /// relay-receipt send, Confirmed and Paid are "filed" as before.
    #[test]
    fn a_template_from_a_dry_run_is_not_labelled_filed() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let dry = insert_return(&db, HEAD, "Submitted");
        db.conn
            .execute(
                "UPDATE form_drafts SET data_json = json_set(data_json, '$.submitted_dry_run', json('true')) WHERE id = ?1",
                [dry],
            )
            .unwrap();
        let template = db.snapshot_template_from_return(dry).unwrap();
        assert_eq!(template.source, TemplateSource::Return { draft_id: dry });
        assert_eq!(template.source.to_db(), format!("return:{dry}"));
        // Read back from the database, it is the same.
        assert_eq!(
            db.get_form_template(HEAD, "2551Q").unwrap().unwrap().source,
            TemplateSource::Return { draft_id: dry }
        );
        for (status, set) in [
            ("Submitted", "json('false')"),
            ("Submitted", "json('false')"),
            ("Confirmed", "json('true')"),
            ("Paid", "json('true')"),
        ] {
            let db = db_with_taxpayer(TaxpayerType::Individual);
            let id = insert_return(&db, HEAD, status);
            db.conn
                .execute(
                    &format!(
                        "UPDATE form_drafts SET data_json = json_set(data_json, '$.submitted_dry_run', {set}, '$.relay_receipt', 'a.b.c') WHERE id = ?1"
                    ),
                    [id],
                )
                .unwrap();
            let template = db.snapshot_template_from_return(id).unwrap();
            assert_eq!(
                template.source,
                TemplateSource::Filed { draft_id: id },
                "{status}"
            );
        }
    }

    /// A template with only stops switched on (`stops`, box keys), stored
    /// the way a "Stop here" switch leaves it.
    fn blank_template(db: &Database, tin: &str, form_code: &str, stops: &[&str]) {
        let fields = stops
            .iter()
            .map(|key| (key.to_string(), TemplateField::Marked { stop: None }))
            .collect();
        insert_template(&db.conn, tin, form_code, &fields, &TemplateSource::Blank).unwrap();
    }

    #[test]
    fn template_from_a_return_pins_the_answers_that_carry() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let filed = insert_return(&db, HEAD, "Confirmed");
        let template = db.snapshot_template_from_return(filed).unwrap();
        assert_eq!(template.tin, HEAD);
        assert_eq!(template.source, TemplateSource::Filed { draft_id: filed });
        // PT010 at 3%: the select's official option 1.
        assert_eq!(template.fields["drpATC1"], TemplateField::pinned("1"));
        // Never an amount, the 8% choice, a profile box or the period.
        for key in template.fields.keys() {
            assert!(
                crate::forms::agent::carry::carries(
                    crate::forms::agent::AgentFormKind::Form2551Q,
                    key
                ),
                "{key}"
            );
        }
        assert!(!template.fields.contains_key("txtATCAmt1"));
        assert!(!template.fields.contains_key("frm2551Qv2018:taxRate"));

        // D7: one template per form per branch; a snapshot replaces it.
        let draft = insert_return_at(
            &db,
            HEAD,
            "Draft",
            2,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        let replaced = db.snapshot_template_from_return(draft).unwrap();
        assert_eq!(replaced.source, TemplateSource::Return { draft_id: draft });
        assert_eq!(replaced.id, template.id);
        assert_eq!(db.list_form_templates(HEAD).unwrap().len(), 1);
    }

    #[test]
    fn update_keeps_the_stop_switches() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let filed = insert_return(&db, HEAD, "Confirmed");
        db.snapshot_template_from_return(filed).unwrap();
        db.set_template_stop(HEAD, "2551Q", "drpATC1", Some(true))
            .unwrap();
        db.set_template_stop(HEAD, "2551Q", "txtATCAmt1", Some(true))
            .unwrap();
        db.set_template_stop(HEAD, "2551Q", "frm2551Qv2018:txt15", Some(false))
            .unwrap();
        let switches = db
            .get_form_template(HEAD, "2551Q")
            .unwrap()
            .unwrap()
            .stop_edits();
        // The tab's Update takes the newest return again.
        let updated = db
            .snapshot_template_from_latest_return(HEAD, "2551Q")
            .unwrap();
        assert_eq!(updated.stop_edits(), switches);
        assert_eq!(
            updated.fields["drpATC1"],
            TemplateField::Kept {
                value: json!("1"),
                stop: Some(true)
            }
        );
        assert_eq!(
            updated.stop_edits(),
            BTreeMap::from([
                ("drpATC1".to_string(), true),
                ("frm2551Qv2018:txt15".to_string(), false),
                ("txtATCAmt1".to_string(), true),
            ])
        );
    }

    #[test]
    fn a_stop_switch_has_three_states_on_every_form() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        // Off with no template: nothing to store, no template made.
        assert!(
            db.set_template_stop(HEAD, "2551Q", "txtATCAmt1", None)
                .unwrap()
                .is_empty()
        );
        assert!(db.get_form_template(HEAD, "2551Q").unwrap().is_none());
        // On: the template row is created.
        let on = db
            .set_template_stop(HEAD, "2551Q", "txtATCAmt1", Some(true))
            .unwrap();
        assert_eq!(on, BTreeMap::from([("txtATCAmt1".to_string(), true)]));
        let template = db.get_form_template(HEAD, "2551Q").unwrap().unwrap();
        assert_eq!(template.source, TemplateSource::Blank);
        assert_eq!(
            template.fields["txtATCAmt1"],
            TemplateField::Marked { stop: None }
        );
        // Never: an automatic stop switched off.
        let never = db
            .set_template_stop(HEAD, "2551Q", "txtATCAmt1", Some(false))
            .unwrap();
        assert_eq!(never, BTreeMap::from([("txtATCAmt1".to_string(), false)]));
        // Back to automatic.
        assert!(
            db.set_template_stop(HEAD, "2551Q", "txtATCAmt1", None)
                .unwrap()
                .is_empty()
        );
        assert!(
            db.get_form_template(HEAD, "2551Q")
                .unwrap()
                .unwrap()
                .fields
                .is_empty()
        );
        // A radio is switched as its item.
        let item = db
            .set_template_stop(HEAD, "2551Q", "frm2551Qv2018:taxTreaty_2", Some(true))
            .unwrap();
        assert_eq!(
            item,
            BTreeMap::from([("frm2551Qv2018:taxTreaty".to_string(), true)])
        );
        // A profile box and a computed box are never stops.
        for key in ["frm2551Qv2018:txtRDOCode", "frm2551Qv2018:txt14"] {
            assert!(matches!(
                db.set_template_stop(HEAD, "2551Q", key, Some(true)),
                Err(TaxProfileError::Invalid(_))
            ));
        }
        // Any form: 1701Q, which the old registry never classified.
        let kind = crate::forms::agent::AgentFormKind::from_code("1701Q").unwrap();
        let first = crate::forms::agent::carry::stoppable(kind)[0];
        let other = db
            .set_template_stop(HEAD, "1701Q", first, Some(true))
            .unwrap();
        assert_eq!(other, BTreeMap::from([(first.to_string(), true)]));
        assert!(db.delete_form_template(HEAD, "2551Q").unwrap());
        assert!(db.get_form_template(HEAD, "2551Q").unwrap().is_none());
    }

    #[test]
    fn a_pinned_answer_can_be_a_stop_too() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let filed = insert_return(&db, HEAD, "Confirmed");
        db.snapshot_template_from_return(filed).unwrap();
        db.set_template_stop(HEAD, "2551Q", "drpATC1", Some(true))
            .unwrap();
        let fields = db.get_form_template(HEAD, "2551Q").unwrap().unwrap().fields;
        assert_eq!(
            fields["drpATC1"],
            TemplateField::Kept {
                value: json!("1"),
                stop: Some(true)
            }
        );
        db.set_template_stop(HEAD, "2551Q", "drpATC1", None)
            .unwrap();
        let fields = db.get_form_template(HEAD, "2551Q").unwrap().unwrap().fields;
        assert_eq!(fields["drpATC1"], TemplateField::pinned("1"));
    }

    #[test]
    fn stored_templates_with_the_old_field_ids_load_as_box_keys() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        for (code, fields) in [
            (
                "2551Q",
                json!({
                    "schedule_1[0].atc": {"kind": "kept", "value": "PT010"},
                    "schedule_1[0].taxable_amount": {"kind": "marked"},
                    "item_13_election": {"kind": "kept", "value": "graduated"},
                }),
            ),
            (
                "1601C",
                json!({
                    "atc": {"kind": "kept", "value": "WW010"},
                    "category_of_agent": {"kind": "marked"},
                }),
            ),
        ] {
            db.conn
                .execute(
                    "INSERT INTO form_templates (tin, form_code, fields_json, source)
                     VALUES (?1, ?2, ?3, 'filed:1')",
                    params![HEAD, code, fields.to_string()],
                )
                .unwrap();
        }
        let q = db.get_form_template(HEAD, "2551Q").unwrap().unwrap();
        assert_eq!(
            q.fields,
            BTreeMap::from([
                ("drpATC1".to_string(), TemplateField::pinned("1")),
                (
                    "txtATCAmt1".to_string(),
                    TemplateField::Marked { stop: None }
                ),
            ])
        );
        let c = db.get_form_template(HEAD, "1601C").unwrap().unwrap();
        assert_eq!(
            c.fields,
            BTreeMap::from([
                (
                    "frm1601c:CatAgent".to_string(),
                    TemplateField::Marked { stop: None }
                ),
                (
                    "frm1601c:txtATC".to_string(),
                    TemplateField::pinned("WW010")
                ),
            ])
        );
        // A switch written over an old template stores box keys only.
        db.set_template_stop(HEAD, "1601C", "frm1601c:txtTax14", Some(true))
            .unwrap();
        let stored: String = db
            .conn
            .query_row(
                "SELECT fields_json FROM form_templates WHERE tin = ?1 AND form_code = '1601C'",
                [HEAD],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!stored.contains("category_of_agent"), "{stored}");
        assert!(stored.contains("frm1601c:CatAgent"), "{stored}");
    }

    #[test]
    fn bulk_copy_follows_conflict_and_missing_form_policies() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let target = add_branch(&db, "00001", &[]);
        let filed = insert_return(&db, HEAD, "Submitted");
        db.snapshot_template_from_return(filed).unwrap();
        blank_template(&db, HEAD, "1601C", &["frm1601c:CatAgent"]);
        db.set_yearly_forms(&target, 2026, &["2551Q"]).unwrap();
        blank_template(&db, &target, "2551Q", &["frm2551Qv2018:taxTreaty"]);
        let both = ["2551Q", "1601C"];

        let skipped = db
            .copy_form_templates(
                HEAD,
                &both,
                &target,
                2026,
                TemplateConflictPolicy::Skip,
                MissingFormPolicy::Skip,
            )
            .unwrap();
        assert_eq!(
            skipped,
            BulkCopyReport {
                skipped_existing: vec!["2551Q".into()],
                skipped_missing_form: vec!["1601C".into()],
                ..BulkCopyReport::default()
            }
        );
        assert!(db.get_form_template(&target, "1601C").unwrap().is_none());

        let replaced = db
            .copy_form_templates(
                HEAD,
                &both,
                &target,
                2026,
                TemplateConflictPolicy::Replace,
                MissingFormPolicy::AddForm,
            )
            .unwrap();
        assert_eq!(
            replaced,
            BulkCopyReport {
                copied: vec!["1601C".into()],
                replaced: vec!["2551Q".into()],
                forms_added: vec!["1601C".into()],
                ..BulkCopyReport::default()
            }
        );
        assert_eq!(
            db.active_form_codes_for_year(&target, 2026).unwrap(),
            vec!["1601C", "2551Q"]
        );
        let copy = db.get_form_template(&target, "2551Q").unwrap().unwrap();
        assert_eq!(
            copy.source,
            TemplateSource::Copy {
                from_tin: HEAD.into()
            }
        );

        assert_eq!(
            copy.fields,
            db.get_form_template(HEAD, "2551Q").unwrap().unwrap().fields
        );

        // D6: an independent copy.
        let head_fields = db.get_form_template(HEAD, "2551Q").unwrap().unwrap().fields;
        db.set_template_stop(&target, "2551Q", "txtATCAmt1", Some(true))
            .unwrap();
        assert_eq!(
            db.get_form_template(HEAD, "2551Q").unwrap().unwrap().fields,
            head_fields
        );

        // A missing source template fails the whole copy.
        let missing = db.copy_form_templates(
            &target,
            &["0605"],
            HEAD,
            2026,
            TemplateConflictPolicy::Replace,
            MissingFormPolicy::AddForm,
        );
        assert!(matches!(missing, Err(TaxProfileError::NotFound(_))));
    }

    #[test]
    fn deleting_a_profile_removes_its_templates_and_empty_taxpayer() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        blank_template(&db, HEAD, "2551Q", &[]);
        db.delete_profile(HEAD).unwrap();
        assert!(db.get_form_template(HEAD, "2551Q").unwrap().is_none());
        assert!(db.get_taxpayer(ROOT).unwrap().is_none());
    }

    fn insert_return_at(
        db: &Database,
        tin: &str,
        status: &str,
        quarter: u8,
        election: crate::forms::form_2551q::Item13Election,
    ) -> i64 {
        let profile = db.get_profile(tin).unwrap().unwrap();
        let mut draft = crate::forms::Form2551QDraft::new_from_profile(&profile, 2026, quarter);
        draft.item_13_election = election;
        draft.schedule_1[0].taxable_amount = 150_000.0;
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json, updated_at)
                 VALUES (?1, '2551Q', 2026, ?2, ?3, ?4, ?5, datetime('now', ?6))",
                params![
                    tin,
                    quarter,
                    format!("Q{quarter}"),
                    status,
                    serde_json::to_string(&draft).unwrap(),
                    format!("+{quarter} minutes")
                ],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    fn year_error(result: Result<impl std::fmt::Debug>) -> String {
        match result {
            Err(TaxProfileError::Invalid(message)) => message,
            other => panic!("expected the tax-year error, got {other:?}"),
        }
    }

    #[test]
    fn every_yearly_forms_write_path_enforces_the_tax_year_bound() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let (min, max) = crate::tax_profile::tax_year_bounds();
        assert_eq!(min, 2010);
        let expected = format!("Choose a tax year from 2010 to {max}.");
        db.set_yearly_forms(HEAD, max, &["2551Q"]).unwrap();
        for year in [min - 1, max + 1] {
            assert_eq!(
                year_error(db.set_yearly_forms(HEAD, year, &["2551Q"])),
                expected
            );
            assert_eq!(year_error(db.clear_yearly_forms(HEAD, year)), expected);
            assert_eq!(
                year_error(db.apply_setup(HEAD, year, "employer", false)),
                expected
            );
            assert_eq!(year_error(db.copy_yearly_forms(HEAD, max, year)), expected);
            assert_eq!(year_error(db.add_tax_year(HEAD, year, true)), expected);
        }
        assert_eq!(db.list_tax_years(HEAD).unwrap(), vec![max]);
    }

    #[test]
    fn tax_years_belong_to_a_branch_persist_empty_and_copy_the_latest_year() {
        let db = db_with_taxpayer(TaxpayerType::Corporation);
        let branch = add_branch(&db, "00001", &[]);
        blank_template(&db, HEAD, "2551Q", &[]);

        let first = db.add_tax_year(HEAD, 2024, true).unwrap();
        assert_eq!(
            first,
            AddedTaxYear {
                year: 2024,
                copied_from: None,
                forms: vec![]
            }
        );
        assert_eq!(db.list_tax_years(HEAD).unwrap(), vec![2024]);

        db.set_yearly_forms(HEAD, 2024, &["2551Q", "1601C"])
            .unwrap();
        db.add_tax_year(HEAD, 2022, false).unwrap();
        let copied = db.add_tax_year(HEAD, 2025, true).unwrap();
        assert_eq!(copied.copied_from, Some(2024));
        assert_eq!(copied.forms, vec!["1601C", "2551Q"]);
        let empty = db.add_tax_year(HEAD, 2026, false).unwrap();
        assert_eq!(empty.copied_from, None);
        assert!(empty.forms.is_empty());
        assert_eq!(
            db.list_tax_years(HEAD).unwrap(),
            vec![2022, 2024, 2025, 2026]
        );

        assert!(matches!(
            db.add_tax_year(HEAD, 2025, true),
            Err(TaxProfileError::Conflict(_))
        ));
        // Another branch of the same taxpayer has its own years.
        assert!(db.list_tax_years(&branch).unwrap().is_empty());
        // Templates are per branch: still exactly one, untouched.
        assert_eq!(db.list_form_templates(HEAD).unwrap().len(), 1);
        // A legacy Forms Set year shows up as a branch year.
        db.save_per_year_forms(
            &branch,
            2023,
            &PerYearFormsSet::from_codes(2023, ["0605"], FormSetSource::Manual),
        )
        .unwrap();
        assert_eq!(db.list_tax_years(&branch).unwrap(), vec![2023]);
        // Clearing every form keeps the year.
        db.clear_yearly_forms(HEAD, 2025).unwrap();
        assert!(db.list_tax_years(HEAD).unwrap().contains(&2025));
    }

    const NEW_ROOT: &str = "987654321";
    const NEW_HEAD: &str = "98765432100000";

    fn count(db: &Database, sql: &str) -> i64 {
        db.conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Rows under `root` across every TIN-keyed table, profiles included.
    fn rows_under(db: &Database, root: &str) -> i64 {
        let mut total = count(
            db,
            &format!("SELECT count(*) FROM profiles WHERE substr(tin, 1, 9) = '{root}'"),
        );
        for (table, column) in TIN_KEYED_TABLES {
            total += count(
                db,
                &format!("SELECT count(*) FROM {table} WHERE substr({column}, 1, 9) = '{root}'"),
            );
        }
        total
    }

    /// A taxpayer with two branches, years, templates, returns, history,
    /// settings and a COR archive entry.
    fn populated_taxpayer() -> (Database, String, i64, i64) {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(&db, "00001", &[]);
        db.set_yearly_forms(HEAD, 2026, &["2551Q", "1601C"])
            .unwrap();
        db.add_tax_year(&branch, 2025, false).unwrap();
        blank_template(&db, &branch, "2551Q", &["frm2551Qv2018:taxTreaty"]);
        db.copy_form_templates(
            &branch,
            &["2551Q"],
            HEAD,
            2026,
            TemplateConflictPolicy::Replace,
            MissingFormPolicy::AddForm,
        )
        .unwrap();
        let draft = insert_return_at(
            &db,
            HEAD,
            "Draft",
            1,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        let filed = insert_return_at(
            &db,
            &branch,
            "Confirmed",
            2,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        let sql = format!(
            "INSERT INTO submissions (tin, form_type, period, form_data) VALUES ('{branch}', '2551Q', 'Q2', '{{}}');
             INSERT INTO submission_receipts (filename, tin, form_type, period, received_date, received_time, raw_text)
                VALUES ('{branch}-2551Q.xml', '{branch}', '2551Q', 'Q2', '2026-07-01', '10:00', 'receipt');
             INSERT INTO legacy_filed_returns (sha256, tin, form_identity, period, encrypted, source_filename, raw_file, fields_json)
                VALUES ('abc', '{HEAD}', '1601C', '2025-01', 0, 'old.xml', x'00', '{{}}');
             INSERT INTO app_alerts (tin, kind, severity, title, detail) VALUES ('{HEAD}', 'k', 'Warning', 't', 'd');
             INSERT INTO settings (key, value) VALUES ('google_calendar_form_selection:{HEAD}', '[\"2551Q\"]');
             UPDATE profiles SET data_json = json_set(data_json, '$.profile_versions',
                json('[{{\"label\":\"COR\",\"cor\":{{\"tin\":\"{HEAD}\"}}}}]')) WHERE tin = '{HEAD}';"
        );
        db.conn.execute_batch(&sql).unwrap();
        (db, branch, draft, filed)
    }

    fn draft_tin(db: &Database, id: i64) -> String {
        db.conn
            .query_row(
                "SELECT json_extract(data_json, '$.tin') FROM form_drafts WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn moving_the_tin_moves_branches_years_templates_returns_and_history() {
        let (db, branch, draft, filed) = populated_taxpayer();
        let cor_before: String = db
            .conn
            .query_row(
                "SELECT json_extract(data_json, '$.profile_versions') FROM profiles WHERE tin = ?1",
                [HEAD],
                |row| row.get(0),
            )
            .unwrap();
        let old_rows = rows_under(&db, ROOT);

        let moved = db.move_taxpayer_tin("123-456-789", NEW_ROOT).unwrap();
        assert_eq!(moved.taxpayer.tin_root, NEW_ROOT);
        assert_eq!(moved.taxpayer.name, "Juan Dela Cruz");
        let tins: Vec<&str> = moved.branches.iter().map(|b| b.tin.as_str()).collect();
        assert_eq!(tins, vec![NEW_HEAD, "98765432100001"]);
        assert!(db.get_taxpayer(ROOT).unwrap().is_none());
        assert_eq!(rows_under(&db, ROOT), 0);
        assert_eq!(rows_under(&db, NEW_ROOT), old_rows);

        let new_branch = format!("{NEW_ROOT}{}", &branch[9..]);
        assert_eq!(db.list_tax_years(&new_branch).unwrap(), vec![2025]);
        assert_eq!(
            db.active_form_codes_for_year(NEW_HEAD, 2026).unwrap(),
            vec!["1601C", "2551Q"]
        );
        assert!(
            db.get_form_template(&new_branch, "2551Q")
                .unwrap()
                .is_some()
        );
        assert_eq!(
            db.get_form_template(NEW_HEAD, "2551Q")
                .unwrap()
                .unwrap()
                .source,
            TemplateSource::Copy {
                from_tin: new_branch.clone()
            }
        );
        // The editable draft follows; the filed return keeps the TIN it was filed under.
        assert_eq!(draft_tin(&db, draft), NEW_HEAD);
        assert_eq!(draft_tin(&db, filed), branch);
        // The COR archive entry written above is not a full version record,
        // so read the raw JSON rather than the typed profile.
        let (segment1, cor_after): (String, String) = db
            .conn
            .query_row(
                "SELECT json_extract(data_json, '$.tin.segment1'),
                        json_extract(data_json, '$.profile_versions')
                 FROM profiles WHERE tin = ?1",
                [NEW_HEAD],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(segment1, "987");
        assert_eq!(
            cor_after, cor_before,
            "COR versions are a read-only archive"
        );
        assert_eq!(
            db.get_setting(&format!("google_calendar_form_selection:{NEW_HEAD}"))
                .unwrap()
                .as_deref(),
            Some("[\"2551Q\"]")
        );
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM settings WHERE key LIKE '%123456789%'"
            ),
            0
        );
    }

    #[test]
    fn moving_clears_the_old_rows_lent_address_and_copy_and_queue_email_recovers_the_own_email() {
        let db = db_with_taxpayer(TaxpayerType::Individual);
        let branch = add_branch(&db, "00001", &[]);
        db.conn
            .execute_batch(
                "UPDATE profiles
                 SET data_json = json_set(data_json,
                     '$.confirmation_email', '123456789@buwiz.com',
                     '$.copy', json('{\"state\":\"on\",\"hint\":\"r***@example.com\"}'))
                 WHERE tin IN ('12345678900000', '12345678900001')",
            )
            .unwrap();

        db.move_taxpayer_tin(ROOT, NEW_ROOT).unwrap();
        let new_branch = format!("{NEW_ROOT}{}", &branch[9..]);
        for tin in [NEW_HEAD, new_branch.as_str()] {
            let (email_kind, copy_kind): (Option<String>, Option<String>) = db
                .conn
                .query_row(
                    "SELECT json_type(data_json, '$.confirmation_email'),
                            json_type(data_json, '$.copy')
                     FROM profiles WHERE tin = ?1",
                    [tin],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(email_kind, None, "{tin} kept the old row's lent address");
            assert_eq!(copy_kind, None, "{tin} kept the old row's copy state");
        }

        let profile = db.get_profile(NEW_HEAD).unwrap().unwrap();
        assert_eq!(profile.confirmation_email, None);
        assert_eq!(profile.copy, None);
        assert_eq!(
            profile.reresolve_confirmation_email("123456789@buwiz.com", false),
            "head@example.com",
            "an old root's lent address on a queueing draft re-resolves to the person's own email"
        );
    }

    #[test]
    fn moving_to_the_same_root_is_a_no_op() {
        let (db, _, draft, _) = populated_taxpayer();
        let before = rows_under(&db, ROOT);
        let same = db.move_taxpayer_tin(ROOT, "123 456 789").unwrap();
        assert_eq!(same.taxpayer.tin_root, ROOT);
        assert_eq!(rows_under(&db, ROOT), before);
        assert_eq!(draft_tin(&db, draft), HEAD);
    }

    #[test]
    fn moving_onto_a_root_in_use_is_refused_naming_its_taxpayer() {
        let (db, _, _, _) = populated_taxpayer();
        db.create_taxpayer(NewTaxpayer {
            tin_root: NEW_ROOT.into(),
            name: "Example Trading Corp".into(),
            taxpayer_type: TaxpayerType::Corporation,
            birth_date: None,
            head_office: facts("040", "Pasig"),
        })
        .unwrap();
        let before = rows_under(&db, ROOT);
        match db.move_taxpayer_tin(ROOT, NEW_ROOT) {
            Err(TaxProfileError::Conflict(message)) => assert_eq!(
                message,
                "TIN 987-654-321 is already used by Example Trading Corp"
            ),
            other => panic!("expected a conflict, got {other:?}"),
        }
        assert_eq!(rows_under(&db, ROOT), before);
        assert!(matches!(
            db.move_taxpayer_tin("555555555", "666666666"),
            Err(TaxProfileError::NotFound(_))
        ));
    }

    #[test]
    fn moving_is_refused_while_a_return_is_queued() {
        let (db, branch, _, _) = populated_taxpayer();
        insert_return_at(
            &db,
            &branch,
            "Queued",
            3,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        let before = rows_under(&db, ROOT);
        match db.move_taxpayer_tin(ROOT, NEW_ROOT) {
            Err(TaxProfileError::Conflict(message)) => {
                assert!(
                    message.contains("queued for submission (2551Q 2026)"),
                    "{message}"
                );
            }
            other => panic!("expected a conflict, got {other:?}"),
        }
        assert_eq!(rows_under(&db, ROOT), before);
        assert_eq!(rows_under(&db, NEW_ROOT), 0);
    }

    #[test]
    fn a_failed_move_rolls_everything_back() {
        let (db, _, draft, _) = populated_taxpayer();
        db.conn
            .execute_batch(&format!(
                "INSERT INTO penalties_cache (tin, form_type, period, penalty_amount, reason)
                    VALUES ('{HEAD}', '2551Q', 'Q1', 1.0, 'late');
                 CREATE TRIGGER fail_move BEFORE UPDATE ON penalties_cache
                 BEGIN SELECT RAISE(ABORT, 'injected failure'); END;"
            ))
            .unwrap();
        let before = rows_under(&db, ROOT);
        assert!(db.move_taxpayer_tin(ROOT, NEW_ROOT).is_err());
        assert_eq!(rows_under(&db, ROOT), before);
        assert_eq!(rows_under(&db, NEW_ROOT), 0);
        assert!(db.get_taxpayer(ROOT).unwrap().is_some());
        assert!(db.get_taxpayer(NEW_ROOT).unwrap().is_none());
        assert_eq!(draft_tin(&db, draft), HEAD);
        assert!(
            db.get_setting(&format!("google_calendar_form_selection:{HEAD}"))
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn template_snapshots_the_latest_return_of_any_status() {
        use crate::forms::form_2551q::Item13Election;
        let db = db_with_taxpayer(TaxpayerType::Individual);
        match db.snapshot_template_from_latest_return(HEAD, "2551Q") {
            Err(TaxProfileError::NotFound(message)) => assert_eq!(
                message,
                "Open and save a 2551Q return first. The template starts from its answers."
            ),
            other => panic!("expected NotFound, got {other:?}"),
        }
        let filed = insert_return_at(&db, HEAD, "Confirmed", 1, Item13Election::Graduated);
        let latest = insert_return_at(&db, HEAD, "Draft", 2, Item13Election::EightPercent);
        // The first quarter saved last is still not the latest return.
        db.conn
            .execute(
                "UPDATE form_drafts SET updated_at = datetime('now', '+1 day') WHERE id = ?1",
                [filed],
            )
            .unwrap();

        let template = db
            .snapshot_template_from_latest_return(HEAD, "2551q")
            .unwrap();
        assert_eq!(template.source, TemplateSource::Return { draft_id: latest });
        // PT010 at 3%: the select's official option 1.
        assert_eq!(template.fields["drpATC1"], TemplateField::pinned("1"));
        // Amounts, the 8% choice, profile and period boxes are never pinned.
        for key in template.fields.keys() {
            assert!(
                crate::forms::agent::carry::carries(
                    crate::forms::agent::AgentFormKind::Form2551Q,
                    key
                ),
                "{key}"
            );
        }
        assert!(!template.fields.contains_key("frm2551Qv2018:taxRate"));
        assert!(!template.fields.contains_key("txtATCAmt1"));

        // "Use as template" on a chosen return replaces the one template.
        let replaced = db.snapshot_template_from_return(filed).unwrap();
        assert_eq!(replaced.source, TemplateSource::Filed { draft_id: filed });
        assert_eq!(db.list_form_templates(HEAD).unwrap().len(), 1);

        assert!(matches!(
            db.snapshot_template_from_return(9_999),
            Err(TaxProfileError::NotFound(_))
        ));
    }

    /// Rows keyed exactly by `tin` across every TIN-keyed table and profiles.
    fn rows_at(db: &Database, tin: &str) -> i64 {
        let mut total = count(
            db,
            &format!("SELECT count(*) FROM profiles WHERE tin = '{tin}'"),
        );
        for (table, column) in TIN_KEYED_TABLES {
            total += count(
                db,
                &format!("SELECT count(*) FROM {table} WHERE {column} = '{tin}'"),
            );
        }
        total
    }

    #[test]
    fn moving_a_branch_code_moves_only_that_branch() {
        let (db, branch, _, filed) = populated_taxpayer();
        let draft = insert_return_at(
            &db,
            &branch,
            "Draft",
            1,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        db.conn
            .execute_batch(&format!(
                "INSERT INTO settings (key, value) VALUES ('google_calendar_form_selection:{branch}', '[]');
                 UPDATE profiles SET data_json = json_set(data_json, '$.profile_versions',
                    json('[{{\"label\":\"COR\",\"cor\":{{\"tin\":\"{branch}\"}}}}]')) WHERE tin = '{branch}';"
            ))
            .unwrap();
        let cor = |tin: &str| -> String {
            db.conn
                .query_row(
                    "SELECT json_extract(data_json, '$.profile_versions') FROM profiles WHERE tin = ?1",
                    [tin],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let cor_before = cor(&branch);
        let head_before = rows_at(&db, HEAD);
        let branch_before = rows_at(&db, &branch);
        db.conn
            .execute(
                "UPDATE profiles
                 SET data_json = json_set(data_json,
                     '$.confirmation_email', '123456789@buwiz.com',
                     '$.copy', json('{\"state\":\"off\"}'))
                 WHERE tin = ?1",
                [&branch],
            )
            .unwrap();

        let moved = db.move_branch_code(&branch, "00007").unwrap();
        let new_tin = "12345678900007";
        assert_eq!(moved.tin, new_tin);
        assert_eq!(moved.branch_code, "00007");
        assert_eq!(moved.name, "Store 00001");
        assert_eq!(rows_at(&db, &branch), 0);
        assert_eq!(rows_at(&db, new_tin), branch_before);
        assert_eq!(
            rows_at(&db, HEAD),
            head_before,
            "the head office is untouched"
        );
        assert_eq!(db.list_tax_years(new_tin).unwrap(), vec![2025]);
        assert!(db.get_form_template(new_tin, "2551Q").unwrap().is_some());
        assert_eq!(
            db.get_form_template(HEAD, "2551Q").unwrap().unwrap().source,
            TemplateSource::Copy {
                from_tin: new_tin.into()
            }
        );
        assert_eq!(draft_tin(&db, draft), new_tin);
        assert_eq!(draft_tin(&db, filed), branch, "filed history keeps its TIN");
        assert_eq!(
            cor(new_tin),
            cor_before,
            "COR versions are a read-only archive"
        );
        let branch_field: String = db
            .conn
            .query_row(
                "SELECT json_extract(data_json, '$.tin.branch') FROM profiles WHERE tin = ?1",
                [new_tin],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(branch_field, "00007");
        let (email_kind, copy_kind): (Option<String>, Option<String>) = db
            .conn
            .query_row(
                "SELECT json_type(data_json, '$.confirmation_email'),
                        json_type(data_json, '$.copy')
                 FROM profiles WHERE tin = ?1",
                [new_tin],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(email_kind, None);
        assert_eq!(copy_kind, None);
        assert!(
            db.get_setting(&format!("google_calendar_form_selection:{new_tin}"))
                .unwrap()
                .is_some()
        );
        // Same code: no-op.
        assert_eq!(db.move_branch_code(new_tin, "00007").unwrap().tin, new_tin);
    }

    #[test]
    fn moving_a_branch_code_is_refused_for_bad_codes_clashes_and_queued_returns() {
        let (db, branch, _, _) = populated_taxpayer();
        let other = add_branch(&db, "00003", &[]);
        let message = |result: Result<ResolvedBranch>| match result {
            Err(TaxProfileError::Invalid(message) | TaxProfileError::Conflict(message)) => message,
            other => panic!("expected a refusal, got {other:?}"),
        };
        assert_eq!(
            message(db.move_branch_code(&branch, "00003")),
            "Branch 00003 already exists."
        );
        assert_eq!(
            message(db.move_branch_code(&branch, "00000")),
            "Branch 00000 already exists."
        );
        for bad in ["3", "0003", "000003", "0a003"] {
            assert_eq!(
                message(db.move_branch_code(&branch, bad)),
                "Branch code is 5 digits, like 00001."
            );
        }
        assert_eq!(
            message(db.move_branch_code(HEAD, "00009")),
            "The head office code 00000 cannot change."
        );
        insert_return_at(
            &db,
            &other,
            "Queued",
            1,
            crate::forms::form_2551q::Item13Election::Graduated,
        );
        let before = rows_at(&db, &other);
        assert!(message(db.move_branch_code(&other, "00009")).contains("queued for submission"));
        assert_eq!(rows_at(&db, &other), before);
        assert_eq!(rows_at(&db, "12345678900009"), 0);
    }

    #[test]
    fn a_failed_branch_code_move_rolls_back() {
        let (db, branch, _, filed) = populated_taxpayer();
        db.conn
            .execute_batch(
                "CREATE TRIGGER fail_move BEFORE UPDATE ON submission_receipts
                 BEGIN SELECT RAISE(ABORT, 'injected failure'); END;",
            )
            .unwrap();
        let before = rows_at(&db, &branch);
        assert!(db.move_branch_code(&branch, "00008").is_err());
        assert_eq!(rows_at(&db, &branch), before);
        assert_eq!(rows_at(&db, "12345678900008"), 0);
        assert!(db.get_branch(&branch).unwrap().is_some());
        assert_eq!(draft_tin(&db, filed), branch);
    }
}
