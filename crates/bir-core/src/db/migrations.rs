//! Database schema migration engine.

use rusqlite::{Connection, OptionalExtension};
use tracing::info;

use crate::db::DbError;

pub(crate) const CURRENT_MIGRATION_VERSION: i32 = 32;

const NO_CONFIRMED_PROFILE_EVIDENCE_REASON: &str =
    "No confirmed effective profile evidence for this taxable year; review required";
const NO_LONGER_VALID_MIGRATION_SUGGESTION_REASON: &str =
    "No longer suggested by the confirmed effective profile; review required";

pub(crate) fn migrate_database(conn: &Connection) -> Result<(), DbError> {
    let mut version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;

    if version > CURRENT_MIGRATION_VERSION {
        return Err(DbError::NewerVersion);
    }

    if version == 0 {
        // Check if this is an existing unversioned database (legacy)
        let has_profiles: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='profiles'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);

        if has_profiles {
            // A database with the app's tables and no version: an unversioned
            // legacy file, or a copy that lost its version on the way (see
            // `version_by_shape`). Start from the newest migration its
            // schema shows, never from the top: v1 for a legacy file, whose
            // v2+ migrations then run in order (v1 is CREATE TABLE IF NOT
            // EXISTS, so running it again is safe).
            version = version_by_shape(conn)?;
            info!(
                "Database without a schema version detected. Its schema shows v{version}; migrating from there."
            );
            conn.pragma_update(None, "user_version", version)?;
        }
    }

    let migrations = [
        // v1: The complete current schema
        "
        CREATE TABLE IF NOT EXISTS tax_deadlines (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            form_type TEXT NOT NULL,
            due_date TEXT NOT NULL,
            description TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS announcements (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            source TEXT NOT NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            published_at TEXT NOT NULL,
            read_status BOOLEAN NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS bir_notices (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            external_id TEXT NOT NULL,
            source TEXT NOT NULL,
            source_kind TEXT NOT NULL,
            source_url TEXT,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            notice_type TEXT NOT NULL,
            rdo_code TEXT,
            form_code TEXT,
            deadline TEXT,
            image_url TEXT,
            posted_at TEXT,
            fetched_at TEXT NOT NULL DEFAULT (datetime('now')),
            raw_json TEXT,
            read_status BOOLEAN NOT NULL DEFAULT 0,
            UNIQUE(source_kind, external_id)
        );
        CREATE INDEX IF NOT EXISTS idx_bir_notices_posted_at ON bir_notices(posted_at);
        CREATE INDEX IF NOT EXISTS idx_bir_notices_deadline ON bir_notices(deadline);
        CREATE INDEX IF NOT EXISTS idx_bir_notices_form_code ON bir_notices(form_code);
        CREATE INDEX IF NOT EXISTS idx_bir_notices_rdo_code ON bir_notices(rdo_code);

        CREATE TABLE IF NOT EXISTS penalties_cache (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT NOT NULL,
            form_type TEXT NOT NULL,
            period TEXT NOT NULL,
            penalty_amount REAL NOT NULL,
            reason TEXT NOT NULL,
            is_high_risk BOOLEAN NOT NULL DEFAULT 0,
            calculated_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (tin) REFERENCES profiles(tin)
        );

        CREATE TABLE IF NOT EXISTS profiles (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT UNIQUE NOT NULL,
            data_json TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS submissions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT NOT NULL,
            form_type TEXT NOT NULL,
            period TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'draft',
            form_data TEXT NOT NULL,
            submitted_at TEXT,
            filename TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (tin) REFERENCES profiles(tin)
        );

        CREATE TABLE IF NOT EXISTS form_drafts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT NOT NULL,
            form_code TEXT NOT NULL,
            taxable_year INTEGER NOT NULL,
            quarter INTEGER,
            status TEXT NOT NULL DEFAULT 'Draft',
            data_json TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(tin, form_code, taxable_year, quarter)
        );
        CREATE INDEX IF NOT EXISTS idx_form_drafts_tin_year ON form_drafts(tin, form_code, taxable_year);

        CREATE TABLE IF NOT EXISTS submission_receipts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            filename TEXT NOT NULL,
            tin TEXT NOT NULL,
            form_type TEXT NOT NULL,
            period TEXT NOT NULL,
            received_date TEXT NOT NULL,
            received_time TEXT NOT NULL,
            source_from TEXT,
            raw_text TEXT NOT NULL,
            raw_html TEXT,
            email_received_at TEXT,
            content_key TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- #860: one stored row per receipt mail. The content key is the receipt's own
        -- identity: an exact redelivery conflicts and is ignored; a later mail is a new
        -- row and can never overwrite an earlier receipt.
        CREATE UNIQUE INDEX IF NOT EXISTS idx_submission_receipts_content_key
            ON submission_receipts(content_key);

        CREATE TABLE IF NOT EXISTS receipt_mail_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            receipt_id INTEGER NOT NULL,
            uidvalidity INTEGER NOT NULL,
            uid INTEGER NOT NULL,
            mailbox TEXT NOT NULL,
            message_id TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(uidvalidity, uid, mailbox)
        );

        CREATE TABLE IF NOT EXISTS receipt_mail_skips (
            uidvalidity INTEGER NOT NULL,
            uid INTEGER NOT NULL,
            mailbox TEXT NOT NULL,
            reason TEXT NOT NULL,
            size INTEGER,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(uidvalidity, uid, mailbox, reason)
        );



        -- Actionable application health events surfaced in the Notifications
        -- page. Distinct from `bir_notices`, which carries BIR's own external
        -- announcements; these are conditions THIS app hit and the user can act
        -- on (an expired Google token, a profile row this build cannot read).
        --
        -- `tin` scopes an alert to one taxpayer profile; NULL means it applies
        -- to the whole application.
        --
        -- The UNIQUE(tin, kind) index is load-bearing. Sources fire repeatedly -
        -- the email cron retries every 60 seconds - so alerts are upserted:
        -- `occurrences` counts, `last_seen_at` moves, and the row stays single.
        -- Without it the table would gain 1,440 rows a day from one broken token.
        CREATE TABLE IF NOT EXISTS app_alerts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT,
            kind TEXT NOT NULL,
            severity TEXT NOT NULL,
            title TEXT NOT NULL,
            detail TEXT NOT NULL,
            action TEXT,
            occurrences INTEGER NOT NULL DEFAULT 1,
            first_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
            last_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
            resolved_at TEXT
        );

        -- COALESCE keeps the uniqueness working for application-wide alerts;
        -- SQLite treats NULLs as distinct in a plain UNIQUE index, which would
        -- let every app-wide alert duplicate freely.
        CREATE UNIQUE INDEX IF NOT EXISTS idx_app_alerts_scope_kind
            ON app_alerts (COALESCE(tin, ''), kind);

        CREATE TABLE IF NOT EXISTS job_queue (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            job_type TEXT NOT NULL DEFAULT 'Custom',
            cron_expr TEXT,
            command TEXT,
            status TEXT NOT NULL DEFAULT 'Queued',
            retries INTEGER NOT NULL DEFAULT 0,
            last_run_at TEXT,
            next_run_at TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            output_log TEXT
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        ",
        // v2: Data Providers for integrations
        "
        CREATE TABLE IF NOT EXISTS data_providers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            profile_tin TEXT NOT NULL,
            provider_id TEXT NOT NULL,
            name TEXT NOT NULL,
            credentials_json TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (profile_tin) REFERENCES profiles(tin)
        );
        ",
        // v3: Add unique index on submissions for import deduplication.
        // Existing duplicate rows (from prior buggy imports) are cleaned up first.
        // Use COALESCE so NULL submitted_at values are treated as equal (SQLite NULL != NULL).
        "
        DELETE FROM submissions
        WHERE id NOT IN (
            SELECT MIN(id) FROM submissions
            GROUP BY tin, form_type, period, COALESCE(submitted_at, '')
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_submissions_dedup
            ON submissions(tin, form_type, period, COALESCE(submitted_at, ''));
        ",
        // v4: Promote legacy compat boolean flags from profile JSON into
        // normalized fields. This is a Rust-side data migration (no DDL change).
        // The SQL marker is a no-op that just advances the user_version.
        //
        // Handled below in `migrate_v4_compat_fields()` after the SQL loop.
        "SELECT 1; -- v4 marker: compat field promotion (Rust-side)",
        // v5: Add period_key column for unified period handling.
        // Column addition is handled in Rust (below) to be idempotent
        // since SQLite does not support ADD COLUMN IF NOT EXISTS.
        "SELECT 1; -- v5 marker: period_key column (Rust-side)",
        // v6: Static tax-calendar marker.
        //
        // The official recurring calendar now lives in `calendar_rules.rs` as
        // compiled base rules. Fresh databases should not create the removed
        // calendar CRUD tables (`tax_calendars`, `tax_deadline_rules`,
        // `tax_deadline_overrides`, `resolved_tax_deadlines`). Existing
        // databases keep those legacy tables untouched.
        "SELECT 1; -- v6 marker: static tax calendar rules",
        // v7: Per-year Forms Set — the user-owned, authoritative list of which forms a
        // taxpayer files in a given taxable year (replaces the temporal suggestion engine).
        // Populated from a COR (AI-assisted) or manually; read by the dashboard + deadlines.
        "
        CREATE TABLE IF NOT EXISTS per_year_forms (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT NOT NULL,
            taxable_year INTEGER NOT NULL,
            form_code TEXT NOT NULL,
            frequency TEXT NOT NULL,
            active INTEGER NOT NULL DEFAULT 1,
            source TEXT NOT NULL,
            custom INTEGER NOT NULL DEFAULT 0,
            reason TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(tin, taxable_year, form_code)
        );
        CREATE INDEX IF NOT EXISTS idx_per_year_forms_tin_year
            ON per_year_forms(tin, taxable_year);
        ",
        "SELECT 1; -- v8 marker: per-year forms backfill (Rust-side)",
        // v9: Re-run per-year forms backfill with correct obligation_allowed filtering.
        // v8 only checked registered_tax_types_allow_form, missing taxpayer_type,
        // VAT, deprecation, and other checks from obligation_allowed_for_version_and_profile.
        "SELECT 1; -- v9 marker: per-year forms heal (Rust-side)",
        // v10: Google Calendar links and managed event mappings.
        "
        CREATE TABLE IF NOT EXISTS profile_calendar_links (
            profile_tin TEXT PRIMARY KEY,
            google_calendar_id TEXT NOT NULL,
            calendar_name TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            last_synced_at TEXT,
            last_error TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (profile_tin) REFERENCES profiles(tin) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS profile_calendar_events (
            profile_tin TEXT NOT NULL,
            obligation_key TEXT NOT NULL,
            google_event_id TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            taxable_year INTEGER NOT NULL,
            form_code TEXT NOT NULL,
            period_label TEXT NOT NULL,
            last_synced_at TEXT NOT NULL DEFAULT (datetime('now')),
            PRIMARY KEY (profile_tin, obligation_key),
            FOREIGN KEY (profile_tin) REFERENCES profiles(tin) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_profile_calendar_events_tin
            ON profile_calendar_events(profile_tin);
        ",
        // v11: Preserve Forms Set evidence/effective dates and fail-closed review state.
        // Columns are added by Rust below so partially upgraded legacy databases remain safe.
        "SELECT 1; -- v11 marker: Forms Set provenance and conflict state (Rust-side)",
        // v12: Persist the effective-dated profile-version ledger once for
        // legacy profiles. Undated backfills remain review-blocked and do not
        // replace an existing user-owned Forms Set.
        "SELECT 1; -- v12 marker: durable profile-version ledger backfill (Rust-side)",
        // v13: Correct early v12 undated migration backfills that were
        // serialized as Confirmed even though they required date review.
        "SELECT 1; -- v13 marker: explicit NeedsReview profile-version status (Rust-side)",
        // v14: Fail closed stale generated Forms Set rows left by the broad
        // v8/v9 migration inference. Rows are retained for audit and existing
        // draft/snapshot access; only their active filing authority changes.
        "SELECT 1; -- v14 marker: deactivate stale migration Forms Set rows (Rust-side)",
        // v15: Preserve exact raw editor state and immutable rules-based Final
        // Copy snapshots. Columns are added idempotently in Rust because early
        // development builds may contain a partially applied schema.
        "SELECT 1; -- v15 marker: versioned form-rule editor/finalization state (Rust-side)",
        // v16: Bind every immutable Final Copy XML payload to an opaque checked
        // serializer proof. Existing rows remain readable only after proof
        // columns are populated by a reviewed migration.
        "SELECT 1; -- v16 marker: checked Final Copy payload proof (Rust-side)",
        // v17: Persist every component of the exact reviewed FormRevisionKey.
        // Nullable additive columns leave projected legacy pins fail-closed
        // until a reviewed migration supplies the omitted identity fields.
        "SELECT 1; -- v17 marker: exact form-rule revision identity (Rust-side)",
        // v18: One Google OAuth credential set per shared inbox, so reconnect
        // replaces the tokens the confirmation poller actually uses.
        "
        CREATE TABLE IF NOT EXISTS inbox_oauth_tokens (
            email TEXT PRIMARY KEY NOT NULL,
            imap_user TEXT NOT NULL,
            access_token TEXT,
            refresh_token TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        ",
        // v19: Read-only copies of what BIR received, kept when a Submitted or
        // Confirmed return is reverted to Draft for an amendment.
        "SELECT 1; -- v19 marker: amendment snapshots (Rust-side)",
        // v20: Taxpayer -> Branch -> form templates (tax-profile redesign,
        // Phase 1). `taxpayers` groups the existing full-TIN profiles by their
        // 9-digit root; a `profiles` row stays the branch. Tables and the
        // grouping are created in Rust so they can be healed every startup.
        "SELECT 1; -- v20 marker: taxpayers, branch settings, form templates (Rust-side)",
        // v21: Preserve imported historical eBIRForms returns as opaque files.
        "
        CREATE TABLE IF NOT EXISTS legacy_filed_returns (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            sha256 TEXT NOT NULL,
            tin TEXT NOT NULL,
            form_identity TEXT NOT NULL,
            form_id TEXT,
            period TEXT NOT NULL,
            amendment_version INTEGER,
            email_copy TEXT,
            encrypted INTEGER NOT NULL,
            source_filename TEXT NOT NULL,
            raw_file BLOB NOT NULL,
            fields_json TEXT NOT NULL,
            imported_at TEXT NOT NULL DEFAULT (datetime('now')),
            -- Same bytes under a different filename (email copy, new
            -- amendment version) is its own filing record.
            UNIQUE(sha256, source_filename)
        );
        CREATE INDEX IF NOT EXISTS idx_legacy_filed_returns_tin
            ON legacy_filed_returns(tin);
        ",
        // v22: One PIN and one authenticator per taxpayer, stored on the
        // `taxpayers` row instead of on each branch profile, and the app's
        // access mode (solo / helpdesk) inferred for existing installs.
        "SELECT 1; -- v22 marker: taxpayer credentials and access mode (Rust-side)",
        // v23: The tax facts of each branch per tax year, in their own table
        // (`year_facts`), filled once from the profiles (Rust-side).
        "SELECT 1; -- v23 marker: year facts (Rust-side)",
        // v24: The user's own setups (owner decision 14): a name and a body
        // of forms and facts, never a date or anything personal.
        SETUPS_TABLE,
        // v25: Mail-message identity for receipt polling, and removal of the
        // first build's unsalted inbox-verification markers (Rust-side).
        "SELECT 1; -- v25 marker: receipt mail identity and inbox verification cleanup",
        // v26: one stored row per receipt mail. The table rebuild is Rust-side (content keys
        // are hashed there); the SQL marker only advances the version after it.
        "SELECT 1; -- v26 marker: one stored row per receipt mail",
        // v27: restore-held send facts are data in form rows. The feature row is the
        // schema mark of that boundary: a build old enough not to know it must refuse
        // this database rather than send such a row again.
        "
        CREATE TABLE IF NOT EXISTS schema_feature_gates (
            feature TEXT PRIMARY KEY,
            introduced_version INTEGER NOT NULL
        );
        INSERT OR IGNORE INTO schema_feature_gates (feature, introduced_version)
        VALUES ('restore_held_sends', 27);
        ",
        // v28: Sender-authentication evidence on stored receipt mail (Rust-side).
        "SELECT 1; -- v28 marker: receipt authentication evidence",
        // v29: bounded re-read state for unverified receipt mail (Rust-side).
        "SELECT 1; -- v29 marker: bounded receipt mail rereads",
        // v30: account-server confirmation feed state, cached items, raw mail
        // and receipt provenance (Rust-side).
        "SELECT 1; -- v30 marker: account confirmations feed",
        // v31: account profile-details sync (A8): the write outbox and the
        // per-profile memory of what the account holds.
        "
        CREATE TABLE IF NOT EXISTS details_outbox (
            tin TEXT PRIMARY KEY NOT NULL,
            payload_json TEXT NOT NULL,
            base_version INTEGER NOT NULL DEFAULT 0,
            enqueued_at TEXT NOT NULL DEFAULT (datetime('now')),
            attempts INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS details_sync (
            tin TEXT PRIMARY KEY NOT NULL,
            row_id TEXT,
            version INTEGER NOT NULL DEFAULT 0,
            base_json TEXT NOT NULL DEFAULT '{}',
            notice_json TEXT
        );
        ",
        // v32: Mail (Rust-side).
        "SELECT 1; -- v32 marker: account mail",
    ];

    while version < CURRENT_MIGRATION_VERSION {
        let migration_idx = version as usize;
        if let Some(migration_sql) = migrations.get(migration_idx) {
            info!("Applying database migration v{}", version + 1);
            conn.execute_batch(migration_sql)?;
            version += 1;
            conn.pragma_update(None, "user_version", version)?;

            // v4: After the SQL marker is committed, run the Rust data migration.
            if version == 4 {
                migrate_v4_compat_fields(conn)?;
            }

            // v5: Backfill period_key from existing quarter column.
            if version == 5 {
                migrate_v5_backfill_period_key(conn)?;
            }

            // v8: Backfill per-year forms from profile versions.
            if version == 8 {
                migrate_v8_per_year_forms_backfill(conn)?;
            }

            // v9: Heal per-year forms with correct obligation filtering.
            if version == 9 {
                migrate_v9_per_year_forms_heal(conn)?;
            }

            if version == 12 {
                migrate_v12_profile_version_ledger(conn)?;
            }

            if version == 13 {
                migrate_v13_profile_version_review_status(conn)?;
            }

            if version == 14 {
                migrate_v14_stale_migration_backfills(conn)?;
            }

            if version == 15 {
                migrate_v15_form_rule_state(conn)?;
            }

            if version == 16 {
                migrate_v16_checked_final_copy_payload(conn)?;
            }

            if version == 17 {
                migrate_v17_exact_form_rule_identity(conn)?;
            }

            if version == 18 {
                ensure_inbox_oauth_tokens_table(conn)?;
            }

            if version == 19 {
                ensure_amendment_snapshots_table(conn)?;
            }

            if version == 20 {
                migrate_v20_taxpayer_grouping(conn)?;
            }

            if version == 22 {
                migrate_v22_taxpayer_credentials(conn)?;
                infer_v22_access_mode(conn)?;
            }

            if version == 23 {
                migrate_v23_year_facts(conn)?;
            }

            if version == 25 {
                migrate_v25_receipt_mail_and_inbox_verification(conn)?;
            }

            if version == 26 {
                migrate_v26_receipt_rows_one_per_mail(conn)?;
            }

            if version == 28 {
                migrate_v28_receipt_authentication(conn)?;
            }

            if version == 29 {
                migrate_v29_receipt_mail_rechecks(conn)?;
            }

            if version == 30 {
                migrate_v30_account_confirmations(conn)?;
            }

            if version == 32 {
                migrate_v32_account_mail(conn)?;
            }
        } else {
            break;
        }
    }

    // Heal partially upgraded databases even when their user_version already
    // reports the current schema. Early builds could advance past v11 after
    // adding only a subset of these columns.
    migrate_v11_forms_set_provenance(conn)?;

    // Retry/heal v14 even when an early build advanced `user_version` before
    // completing its Rust-side data migration. The update is idempotent and
    // only examines still-active generated migration rows.
    migrate_v14_stale_migration_backfills(conn)?;

    // Heal partially upgraded v15 databases. All DDL below is idempotent.
    migrate_v15_form_rule_state(conn)?;

    // Heal partially upgraded v16 databases. Nullable additions deliberately
    // leave legacy Final Copies fail-closed until a reviewed proof exists.
    migrate_v16_checked_final_copy_payload(conn)?;

    // Heal partially upgraded v17 databases without inferring any omitted
    // exact-key component from a registry or from mutable application state.
    migrate_v17_exact_form_rule_identity(conn)?;

    // Heal v30 databases written by an intermediate branch build. Its table
    // creation and column additions are idempotent.
    migrate_v30_account_confirmations(conn)?;

    // Heal a database whose v32 step was interrupted after the version bump. Idempotent.
    migrate_v32_account_mail(conn)?;

    // Heal partially upgraded v18 databases. CREATE TABLE IF NOT EXISTS is
    // idempotent; the poller must never keep using a sibling profile's dead
    // refresh token after reconnect wrote a shared inbox row.
    ensure_inbox_oauth_tokens_table(conn)?;

    // Heal partially upgraded v19 databases. Idempotent.
    ensure_amendment_snapshots_table(conn)?;

    // Heal partially upgraded v20 databases, and group any profile created
    // since (by an older build or the legacy profile editor) under its
    // taxpayer. Only missing roots are inserted; existing rows never change.
    migrate_v20_taxpayer_grouping(conn)?;

    // Heal partially upgraded v22 databases, and lift any PIN or
    // authenticator a branch profile gained since (older build, profile
    // import) onto its taxpayer. A taxpayer's own credential always wins.
    migrate_v22_taxpayer_credentials(conn)?;

    // Heal a database whose v23 table is missing. Only the table: the
    // backfill runs once, at v23, so a record removed since is not refilled.
    ensure_year_facts_table(conn)?;

    // Heal a database whose v24 table is missing. Idempotent.
    conn.execute_batch(SETUPS_TABLE)?;

    // Heal a database whose v25 table is missing. Idempotent; the data cleanup itself
    // runs once so a verification consciously erased since is not resurrected or re-erased.
    ensure_receipt_mail_messages_table(conn)?;

    // Heal a database whose v26 step was interrupted after the version bump but before the
    // rebuild finished (the loop bumps first, then runs this), or which an older build
    // advanced past without rebuilding. Idempotent: a table that already carries content
    // keys is left exactly as it is.
    migrate_v26_receipt_rows_one_per_mail(conn)?;

    // Heal partially upgraded v28 databases. Nullable columns keep every existing
    // Confirmed return exactly as it was; old receipt bodies did not retain the
    // Authentication-Results header, so no verdict is invented for them. The v29 mail
    // reread state starts empty, which lets one bounded upgrade read happen.
    ensure_receipt_authentication_columns(conn)?;
    ensure_receipt_mail_recheck_columns(conn)?;

    Ok(())
}

fn ensure_receipt_mail_messages_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS receipt_mail_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            receipt_id INTEGER NOT NULL,
            uidvalidity INTEGER NOT NULL,
            uid INTEGER NOT NULL,
            mailbox TEXT NOT NULL,
            message_id TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(uidvalidity, uid, mailbox)
        );
        CREATE TABLE IF NOT EXISTS receipt_mail_skips (
            uidvalidity INTEGER NOT NULL,
            uid INTEGER NOT NULL,
            mailbox TEXT NOT NULL,
            reason TEXT NOT NULL,
            size INTEGER,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(uidvalidity, uid, mailbox, reason)
        );",
    )?;
    if table_exists(conn, "receipt_mail_messages")? {
        let has_message_id = conn
            .prepare("PRAGMA table_info(receipt_mail_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .any(|name| name.map(|name| name == "message_id").unwrap_or(false));
        if !has_message_id {
            conn.execute_batch("ALTER TABLE receipt_mail_messages ADD COLUMN message_id TEXT;")?;
        }
    }
    Ok(())
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool, DbError> {
    if !table_exists(conn, table)? {
        return Ok(false);
    }
    let exists = conn
        .prepare(&format!("PRAGMA table_info({table})"))?
        .query_map([], |row| row.get::<_, String>(1))?
        .any(|name| name.map(|name| name == column).unwrap_or(false));
    Ok(exists)
}

fn ensure_receipt_authentication_columns(conn: &Connection) -> Result<(), DbError> {
    if !table_exists(conn, "submission_receipts")? {
        return Ok(());
    }
    for (column, definition) in [
        ("auth_trusted_header", "INTEGER"),
        ("auth_dkim_result", "TEXT"),
        ("auth_dkim_domain", "TEXT"),
        ("auth_dkim_aligned", "INTEGER"),
        ("auth_spf_result", "TEXT"),
        ("auth_spf_domain", "TEXT"),
        ("auth_spf_aligned", "INTEGER"),
        ("auth_dmarc_result", "TEXT"),
        ("auth_dmarc_domain", "TEXT"),
        ("auth_dmarc_aligned", "INTEGER"),
    ] {
        if !column_exists(conn, "submission_receipts", column)? {
            conn.execute_batch(&format!(
                "ALTER TABLE submission_receipts ADD COLUMN {column} {definition};"
            ))?;
        }
    }
    Ok(())
}

/// v28: evidence columns only. A return already Confirmed before this migration stays
/// Confirmed; because pre-v28 rows did not store the receiving provider's header, their
/// evidence columns stay NULL and their receipts are shown as without evidence rather
/// than either promoted or demoted.
fn migrate_v28_receipt_authentication(conn: &Connection) -> Result<(), DbError> {
    ensure_receipt_authentication_columns(conn)
}

fn migrate_v29_receipt_mail_rechecks(conn: &Connection) -> Result<(), DbError> {
    ensure_receipt_mail_recheck_columns(conn)
}

/// v32: Mail. What the account's server says of each letter and each box, and
/// the read marks it has not heard yet. The table is the step's last act: its
/// presence says that the columns are there too ([`SHAPE_MARKS`]).
fn migrate_v32_account_mail(conn: &Connection) -> Result<(), DbError> {
    for (column, definition) in [
        ("access", "TEXT NOT NULL DEFAULT 'own'"),
        ("test", "INTEGER NOT NULL DEFAULT 0"),
        ("is_new", "INTEGER NOT NULL DEFAULT 0"),
        ("read_unsent", "INTEGER NOT NULL DEFAULT 0"),
        ("amended", "INTEGER"),
    ] {
        if !column_exists(conn, "account_confirmations", column)? {
            conn.execute_batch(&format!(
                "ALTER TABLE account_confirmations ADD COLUMN {column} {definition};"
            ))?;
        }
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS account_mail (
            server_url TEXT NOT NULL,
            account_key TEXT NOT NULL,
            is_on INTEGER NOT NULL DEFAULT 0,
            boxes_json TEXT NOT NULL DEFAULT '[]',
            walked_json TEXT NOT NULL DEFAULT '[]',
            walking_json TEXT,
            checked_at INTEGER,
            asked_at INTEGER,
            failed_at INTEGER,
            retry_after_unix INTEGER,
            PRIMARY KEY (server_url, account_key)
        );",
    )?;
    Ok(())
}

/// v30: the account-server confirmations cache is self-contained. The receipt
/// provenance column is added before `account_confirmations`, whose presence is
/// the shape mark, so a partial older copy reruns the whole healing step.
fn migrate_v30_account_confirmations(conn: &Connection) -> Result<(), DbError> {
    if table_exists(conn, "submission_receipts")?
        && !column_exists(conn, "submission_receipts", "receipt_source")?
    {
        conn.execute_batch(
            "ALTER TABLE submission_receipts
             ADD COLUMN receipt_source TEXT NOT NULL DEFAULT 'bir_email';",
        )?;
    }
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS account_confirmation_feed_state (
            server_url TEXT NOT NULL,
            account_key TEXT NOT NULL,
            newest_stored_at INTEGER,
            last_completed_at TEXT,
            walk_in_progress INTEGER NOT NULL DEFAULT 0,
            walk_cursor TEXT,
            walk_floor_stored_at INTEGER,
            walk_max_stored_at INTEGER,
            walk_seen_cursors TEXT NOT NULL DEFAULT '[]',
            walk_cursor_failures INTEGER NOT NULL DEFAULT 0,
            walk_unreadable_attempts INTEGER NOT NULL DEFAULT 0,
            retry_after_unix INTEGER,
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            PRIMARY KEY (server_url, account_key)
        );
        ",
    )?;
    if table_exists(conn, "account_confirmation_feed_state")? {
        if !column_exists(conn, "account_confirmation_feed_state", "walk_seen_cursors")? {
            conn.execute_batch(
                "ALTER TABLE account_confirmation_feed_state
                 ADD COLUMN walk_seen_cursors TEXT NOT NULL DEFAULT '[]';",
            )?;
        }
        if !column_exists(
            conn,
            "account_confirmation_feed_state",
            "walk_cursor_failures",
        )? {
            conn.execute_batch(
                "ALTER TABLE account_confirmation_feed_state
                 ADD COLUMN walk_cursor_failures INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        if !column_exists(
            conn,
            "account_confirmation_feed_state",
            "walk_unreadable_attempts",
        )? {
            conn.execute_batch(
                "ALTER TABLE account_confirmation_feed_state
                 ADD COLUMN walk_unreadable_attempts INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
    }
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS account_confirmations (
            server_url TEXT NOT NULL,
            account_key TEXT NOT NULL,
            id TEXT NOT NULL,
            profile_id TEXT NOT NULL,
            tin TEXT NOT NULL,
            file_name TEXT,
            form_type TEXT,
            period TEXT,
            bir_received_at INTEGER,
            received_at INTEGER NOT NULL,
            stored_at INTEGER NOT NULL,
            size_bytes INTEGER NOT NULL,
            ticket TEXT,
            sent_through_share INTEGER NOT NULL DEFAULT 0,
            match_state TEXT NOT NULL DEFAULT 'pending',
            matched_return_key TEXT,
            receipt_id INTEGER,
            raw_mail BLOB,
            raw_fetched_at TEXT,
            first_seen_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            PRIMARY KEY (server_url, account_key, id)
        );
        CREATE INDEX IF NOT EXISTS idx_account_confirmations_ticket
            ON account_confirmations(server_url, account_key, ticket);
        CREATE INDEX IF NOT EXISTS idx_account_confirmations_match
            ON account_confirmations(server_url, account_key, match_state, stored_at);
        ",
    )?;
    Ok(())
}

fn ensure_receipt_mail_recheck_columns(conn: &Connection) -> Result<(), DbError> {
    if !table_exists(conn, "receipt_mail_messages")? {
        return Ok(());
    }
    for (column, definition) in [
        ("recheck_count", "INTEGER NOT NULL DEFAULT 0"),
        ("last_body_read_at", "TEXT"),
        ("auth_rule_version", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !column_exists(conn, "receipt_mail_messages", column)? {
            conn.execute_batch(&format!(
                "ALTER TABLE receipt_mail_messages ADD COLUMN {column} {definition};"
            ))?;
        }
    }
    Ok(())
}

/// v26: one stored row per receipt mail. The table loses `UNIQUE(filename)` — an original
/// and its amendment share a filename, and each one's confirmation mail is its own row —
/// and gains `content_key`, the receipt's own identity, so an exact redelivery conflicts
/// and is ignored and no write ever overwrites an earlier receipt.
///
/// Crash safety: the rebuild is ONE transaction — build beside, copy with keys, swap. A kill
/// anywhere inside it rolls everything back: the old table is intact and no `_v26` table is
/// left behind. A kill in the narrow seam after the commit but before the version bump is
/// healed on the next open: a table that already carries content keys is left as it is.
fn migrate_v26_receipt_rows_one_per_mail(conn: &Connection) -> Result<(), DbError> {
    if !table_exists(conn, "submission_receipts")? {
        return Ok(());
    }
    // Defensive: the rebuild below can never leave this table behind (it is one transaction),
    // but a database file copied at the wrong second by outside tools could carry it.
    conn.execute_batch("DROP TABLE IF EXISTS submission_receipts_v26")?;
    let columns: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(submission_receipts)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?
    };
    if columns.iter().any(|column| column == "content_key") {
        return Ok(());
    }
    // The copy below reads `email_received_at`. Only the in-loop v17 hook or the post-loop
    // heal adds that column, and both run too late for a database at version 17 to 25:
    // the v17 hook fires only when a database steps THROUGH 17, and the heal runs after
    // this copy. Add it here first, or the copy fails and the app never opens.
    if !columns.iter().any(|column| column == "email_received_at") {
        conn.execute_batch("ALTER TABLE submission_receipts ADD COLUMN email_received_at TEXT")?;
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE submission_receipts_v26 (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            filename TEXT NOT NULL,
            tin TEXT NOT NULL,
            form_type TEXT NOT NULL,
            period TEXT NOT NULL,
            received_date TEXT NOT NULL,
            received_time TEXT NOT NULL,
            source_from TEXT,
            raw_text TEXT NOT NULL,
            raw_html TEXT,
            email_received_at TEXT,
            content_key TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        )",
    )?;
    let rows = {
        let mut stmt = tx.prepare(
            "SELECT id, filename, tin, form_type, period, received_date, received_time, source_from, raw_text, raw_html, email_received_at, created_at
             FROM submission_receipts ORDER BY id",
        )?;
        stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
                row.get::<_, String>(11)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };
    for (index, row) in rows.iter().enumerate() {
        // The kill-seam test hook errors inside the transaction after this many rows; the
        // transaction rolls back whole, which is the crash proof.
        #[cfg(test)]
        {
            let cut = V26_COPY_CUT_FOR_TEST.with(std::cell::Cell::get);
            if cut > 0 && index >= cut {
                return Err(DbError::Other("v26 copy cut for test".to_string()));
            }
        }
        let _ = index;
        let content_key = crate::db::receipts::receipt_content_key(
            &row.1,
            &row.5,
            &row.6,
            &row.8,
            row.9.as_deref(),
        );
        tx.execute(
            "INSERT INTO submission_receipts_v26
                (id, filename, tin, form_type, period, received_date, received_time, source_from, raw_text, raw_html, email_received_at, created_at, content_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            rusqlite::params![
                row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9, row.10,
                row.11, content_key
            ],
        )?;
    }
    tx.execute_batch(
        "DROP TABLE submission_receipts;
         ALTER TABLE submission_receipts_v26 RENAME TO submission_receipts;
         CREATE UNIQUE INDEX IF NOT EXISTS idx_submission_receipts_content_key
             ON submission_receipts(content_key);
         INSERT OR REPLACE INTO sqlite_sequence(name, seq)
         SELECT 'submission_receipts', COALESCE(MAX(id), 0) FROM submission_receipts;",
    )?;
    tx.commit()?;
    info!(
        "v26: rebuilt submission_receipts as one row per receipt mail ({} rows carried)",
        rows.len()
    );
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Kill-seam for the v26 copy, counted in rows. Thread-local: `cargo test` runs tests
    /// on separate threads, so a parallel migration test can never trip on another test's
    /// armed cut (a process-global flag did exactly that).
    pub(crate) static V26_COPY_CUT_FOR_TEST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// v25: create the mail-message receipt key table and remove unsalted verification markers
/// written by the first #611 build. Never log profile JSON: it carries personal data.
fn migrate_v25_receipt_mail_and_inbox_verification(conn: &Connection) -> Result<(), DbError> {
    ensure_receipt_mail_messages_table(conn)?;
    if !table_exists(conn, "profiles")? {
        return Ok(());
    }
    let mut stmt = conn.prepare("SELECT id, tin, data_json FROM profiles")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, tin, json) = row?;
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
            continue;
        };
        let Some(object) = value.as_object_mut() else {
            continue;
        };
        let old_marker = object
            .get("imap_app_password_verified_key")
            .and_then(|value| value.as_str())
            .map(str::to_string);
        // The pre-v25 marker is a password-derived hash. Without the password there is no
        // way to prove it still belongs to the credential now stored here, so verification is
        // not carried forward: tracking stays as it was, and the user gets one clear notice.
        if old_marker.is_some() {
            conn.execute(
                "INSERT INTO app_alerts (tin, kind, severity, title, detail, action)
                 VALUES (?1, 'mailbox_verification_migration_required', 'Warning', 'Verify your mailbox again', 'This update could not carry over the mailbox verification stored on this device. Your tracking setting was not changed, but no mail is read until Verify succeeds again.', 'open_profile_manager')
                 ON CONFLICT (COALESCE(tin, ''), kind) DO NOTHING",
                rusqlite::params![tin],
            )?;
        }
        let had_stored_value = [
            "imap_app_password_verified_key",
            "imap_app_password_verified_at",
            "imap_app_password_credential_id",
        ]
        .iter()
        .any(|key| object.get(*key).is_some_and(|value| !value.is_null()));
        object.remove("imap_app_password_verified_key");
        object.remove("imap_app_password_verified_at");
        object.remove("imap_app_password_credential_id");
        if had_stored_value {
            conn.execute(
                "UPDATE profiles SET data_json = ?2 WHERE id = ?1",
                rusqlite::params![id, serde_json::to_string(&value)?],
            )?;
        }
    }
    Ok(())
}

/// What the migrations that make a table or a column of their own leave in
/// the schema, newest first: `(version, table, column)`.
///
/// Every mark is made by its migration's own step and by nothing an older
/// build runs, and the steps run in order, so a mark's presence says every
/// migration up to its version ran. A migration with no table or column of
/// its own (a data step) has no mark here: 2 to 6, 8, 9 and 11 to 17 have
/// none, so a copy that lost its version there reads as the mark below and
/// those steps run again, as they all did before.
const SHAPE_MARKS: &[(i32, &str, Option<&str>)] = &[
    (32, "account_mail", None),
    (31, "details_sync", None),
    (30, "account_confirmations", None),
    (29, "receipt_mail_messages", Some("recheck_count")),
    (28, "submission_receipts", Some("auth_trusted_header")),
    (27, "schema_feature_gates", None),
    (26, "submission_receipts", Some("content_key")),
    (25, "receipt_mail_messages", None),
    (24, "setups", None),
    (23, "year_facts", None),
    (22, "taxpayers", Some("pin_hash")),
    (21, "legacy_filed_returns", None),
    (20, "taxpayers", None),
    (19, "amendment_snapshots", None),
    (18, "inbox_oauth_tokens", None),
    (10, "profile_calendar_links", None),
    (7, "per_year_forms", None),
];

/// The schema version of a database that has the app's tables and
/// `user_version` 0, read from its schema.
///
/// SQLCipher's `sqlcipher_export` copies the schema and the rows but not
/// `user_version`, so a database the encrypted build restored from a backup,
/// and the database inside every backup archive it exported, says 0 whatever
/// its schema is. Read as "legacy, version 1", such a copy had every
/// migration run over it again, and the one-time data steps (the v8 and v9
/// per-year forms backfills among them) replaced what the person had set
/// since. The export and the restore now carry the version across
/// (`export.rs`, `import.rs`); this is for the copies made before that.
///
/// The answer is the newest of [`SHAPE_MARKS`] the schema has, or 1 when it
/// has none (an unversioned legacy file). It is never above the version the
/// database was at: a migration without a mark may run again, as all of them
/// did before; none is skipped.
fn version_by_shape(conn: &Connection) -> Result<i32, DbError> {
    for (version, table, column) in SHAPE_MARKS {
        let there = match column {
            None => table_exists(conn, table)?,
            Some(column) => conn
                .query_row(
                    "SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2",
                    [table, column],
                    |_| Ok(()),
                )
                .optional()?
                .is_some(),
        };
        if there {
            return Ok(*version);
        }
    }
    Ok(1)
}

/// v24: the `setups` table.
const SETUPS_TABLE: &str = "
    CREATE TABLE IF NOT EXISTS setups (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        body_json TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    );
";

fn ensure_year_facts_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS year_facts (
            tin TEXT NOT NULL,
            taxable_year INTEGER NOT NULL,
            facts_json TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            PRIMARY KEY (tin, taxable_year)
        );",
    )?;
    Ok(())
}

/// v23: the tax facts of each branch per tax year (owner decisions 4-6).
///
/// For every branch and every year it has (`branch_json.tax_years` and the
/// years of its `per_year_forms`), one record filled from the confirmed
/// profile version that covers the year when exactly one does, else from
/// the flat profile fields ([`crate::tax_profile::YearFacts::backfill`]).
/// The head office owns the income type, the 8% or graduated choice and the
/// EOPT tier for every branch, so its records cover every year any branch
/// of the taxpayer has, and its election is the flat `tax_elections` entry
/// of the year: its own, else another branch's. A branch's own record
/// holds only the facts it owns. `profiles.data_json` is not touched: the
/// flat fields and `profile_versions` stay as stored. Existing records are
/// kept (idempotent).
fn migrate_v23_year_facts(conn: &Connection) -> Result<(), DbError> {
    ensure_year_facts_table(conn)?;
    if !table_exists(conn, "profiles")? {
        return Ok(());
    }
    let written = super::taxpayers::backfill_year_facts(conn)?;
    if written > 0 {
        info!("v23 migration: wrote {} year facts records", written);
    }
    Ok(())
}

fn table_exists(conn: &Connection, table: &str) -> Result<bool, DbError> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [table],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// v22: a PIN and an authenticator belong to the taxpayer, not the branch.
///
/// Adds nullable `taxpayers.pin_hash` / `taxpayers.totp_secret`, fills each
/// one that is still NULL from the taxpayer's branch profiles (the head
/// office first, else the lowest TIN that has one — the precedence the shell
/// used while credentials lived on every branch), then clears
/// `profile_pin_hash` / `totp_secret` on every profile row. Only those two
/// keys of `profiles.data_json` are edited (`json_set`), so COR versions and
/// every other stored byte stay as they were. Idempotent.
fn migrate_v22_taxpayer_credentials(conn: &Connection) -> Result<(), DbError> {
    if !table_exists(conn, "taxpayers")? {
        return Ok(());
    }
    let columns = {
        let mut stmt = conn.prepare("PRAGMA table_info(taxpayers)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
    };
    for column in ["pin_hash", "totp_secret"] {
        if !columns.contains(column) {
            conn.execute(
                &format!("ALTER TABLE taxpayers ADD COLUMN {column} TEXT"),
                [],
            )?;
        }
    }
    if !table_exists(conn, "profiles")? {
        return Ok(());
    }

    let mut lifted = 0usize;
    for (key, column) in [
        ("profile_pin_hash", "pin_hash"),
        ("totp_secret", "totp_secret"),
    ] {
        lifted += conn.execute(
            &format!(
                "UPDATE taxpayers SET {column} = (
                     SELECT json_extract(p.data_json, '$.{key}') FROM profiles p
                     WHERE length(p.tin) >= 9 AND substr(p.tin, 1, 9) = taxpayers.tin_root
                       AND json_valid(p.data_json)
                       AND json_type(p.data_json, '$.{key}') = 'text'
                       AND json_extract(p.data_json, '$.{key}') <> ''
                     ORDER BY CASE WHEN length(p.tin) > 9
                                    AND substr(p.tin, 10) NOT GLOB '*[^0]*'
                               THEN 0 ELSE 1 END,
                              p.tin
                     LIMIT 1)
                 WHERE {column} IS NULL"
            ),
            [],
        )?;
    }
    let cleared = conn.execute(
        "UPDATE profiles
         SET data_json = json_set(data_json, '$.profile_pin_hash', NULL, '$.totp_secret', NULL)
         WHERE json_valid(data_json)
           AND (json_type(data_json, '$.profile_pin_hash') <> 'null'
                OR json_type(data_json, '$.totp_secret') <> 'null')",
        [],
    )?;
    if cleared > 0 {
        info!(
            "v22 migration: taxpayer credentials moved off {} branch profiles ({} taxpayer columns touched)",
            cleared, lifted
        );
    }
    Ok(())
}

/// v22, once: decide the access mode of an existing install. An admin PIN or
/// authenticator in settings means a help desk; otherwise, with taxpayers,
/// the earliest-created one is the owner of a solo install. A fresh install
/// stays unset until first-launch setup.
fn infer_v22_access_mode(conn: &Connection) -> Result<(), DbError> {
    if !table_exists(conn, "settings")? {
        return Ok(());
    }
    let setting = |key: &str| -> Result<Option<String>, DbError> {
        Ok(conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get::<_, String>(0)
            })
            .optional()?)
    };
    if setting("access_mode")?.is_some() {
        return Ok(());
    }
    let put = |key: &str, value: &str| -> Result<(), DbError> {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            [key, value],
        )?;
        Ok(())
    };
    if setting("app_lock_pin_hash")?.is_some() || setting("app_totp_secret")?.is_some() {
        put("access_mode", "helpdesk")?;
        info!("v22 migration: access mode helpdesk (admin credentials present)");
        return Ok(());
    }
    if !table_exists(conn, "taxpayers")? {
        return Ok(());
    }
    let owner: Option<String> = conn
        .query_row(
            "SELECT tin_root FROM taxpayers WHERE tin_root <> ?1
             ORDER BY created_at, tin_root LIMIT 1",
            [crate::tax_profile::RESERVED_ADMIN_TIN_ROOT],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(root) = owner {
        put("access_mode", "solo")?;
        put("admin_tin_root", &root)?;
        info!(
            "v22 migration: access mode solo, owner {}",
            crate::logging::tin_for_log(&root)
        );
    }
    Ok(())
}

/// Add the omitted exact [`FormRevisionKey`](bir_rules::FormRevisionKey)
/// components to draft pins, immutable Final Copies, and migration audit rows.
///
/// Columns remain nullable only for additive SQLite compatibility. Persistence
/// writes every component for new pins. The read boundary rejects a projected
/// legacy pin whose new columns are NULL, requiring a reviewed migration
/// instead of silently resolving it through a current registry.
fn migrate_v17_exact_form_rule_identity(conn: &Connection) -> Result<(), DbError> {
    let table_columns: [(&str, &[(&str, &str)]); 4] = [
        (
            "form_drafts",
            &[
                ("rule_set_form_code", "TEXT"),
                ("rule_set_form_revision", "TEXT"),
                ("rule_set_official_package_version", "TEXT"),
            ],
        ),
        (
            "form_finalizations",
            &[
                ("rule_set_form_code", "TEXT"),
                ("rule_set_form_revision", "TEXT"),
                ("rule_set_official_package_version", "TEXT"),
            ],
        ),
        (
            "submission_receipts",
            &[
                // The email's own Date header, RFC 3339. BIR's received stamp is
                // parsed from the body; this is when the message arrived.
                ("email_received_at", "TEXT"),
            ],
        ),
        (
            "form_rule_migrations",
            &[
                ("from_rule_set_form_code", "TEXT"),
                ("from_rule_set_form_revision", "TEXT"),
                ("from_rule_set_official_package_version", "TEXT"),
                ("to_rule_set_form_code", "TEXT"),
                ("to_rule_set_form_revision", "TEXT"),
                ("to_rule_set_official_package_version", "TEXT"),
            ],
        ),
    ];

    let mut added_columns = 0usize;
    for (table, required_columns) in table_columns {
        let table_exists: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
                [table],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !table_exists {
            continue;
        }

        let column_names = {
            let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
            stmt.query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<std::collections::BTreeSet<_>, _>>()?
        };
        for (column, definition) in required_columns {
            if !column_names.contains(*column) {
                conn.execute(
                    &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                    [],
                )?;
                added_columns += 1;
            }
        }
    }

    if added_columns > 0 {
        info!(
            "v17 migration: added {} exact form-rule identity columns",
            added_columns
        );
    }
    Ok(())
}

/// v20: taxpayer grouping, per-branch settings and one template per form per
/// branch (tax-profile redesign D2, D7, D11).
///
/// Schema choice: a `profiles` row stays the branch. Its full TIN is already
/// the key of every TIN-keyed table, so nothing is re-keyed; the branch name
/// and the per-field "same as head office" flags live in the nullable
/// `profiles.branch_json` column (NULL = legacy row: every fact is its own,
/// default name). Taxpayer-level facts live in `taxpayers`, keyed by root.
///
/// `profiles.data_json` is never rewritten here, so confirmed COR versions
/// and every other stored profile byte stay exactly as they were.
fn migrate_v20_taxpayer_grouping(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS taxpayers (
            tin_root TEXT PRIMARY KEY NOT NULL
                CHECK (length(tin_root) = 9 AND tin_root NOT GLOB '*[^0-9]*'),
            name TEXT NOT NULL,
            taxpayer_type TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            data_json TEXT NOT NULL DEFAULT '{}'
        );

        CREATE TABLE IF NOT EXISTS form_templates (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tin TEXT NOT NULL,
            form_code TEXT NOT NULL,
            fields_json TEXT NOT NULL,
            source TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            UNIQUE(tin, form_code)
        );",
    )?;

    let has_profiles: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='profiles'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !has_profiles {
        return Ok(());
    }
    let has_branch_json = {
        let mut stmt = conn.prepare("PRAGMA table_info(profiles)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
            .contains("branch_json")
    };
    if !has_branch_json {
        conn.execute("ALTER TABLE profiles ADD COLUMN branch_json TEXT", [])?;
    }

    super::taxpayers::sync_taxpayer_rows(conn)
}

/// Shared Gmail / IMAP OAuth credentials keyed by inbox email.
///
/// Several taxpayer profiles can point at the same mailbox. The confirmation
/// poller must read this row rather than the first matching `profiles` row,
/// otherwise a reconnect on Jane leaves Alejandro's dead refresh token in use.
/// One row per Submitted or Confirmed return reverted for amendment. Rows are
/// never updated or deleted by the app.
fn ensure_amendment_snapshots_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS amendment_snapshots (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            form_code TEXT NOT NULL,
            tin TEXT NOT NULL,
            taxable_year INTEGER NOT NULL,
            period_key TEXT NOT NULL,
            status_at_revert TEXT NOT NULL,
            submitted_at TEXT,
            confirmed_at TEXT,
            receipt_id INTEGER,
            submission_filename TEXT,
            submitted_xml TEXT,
            payload_source TEXT NOT NULL,
            draft_json TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_amendment_snapshots_return
            ON amendment_snapshots(tin, form_code, taxable_year, period_key);",
    )?;
    Ok(())
}

fn ensure_inbox_oauth_tokens_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS inbox_oauth_tokens (
            email TEXT PRIMARY KEY NOT NULL,
            imap_user TEXT NOT NULL,
            access_token TEXT,
            refresh_token TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// Add the opaque checked-payload proof alongside existing Final Copy XML.
///
/// The columns are nullable only for additive SQLite compatibility. The load
/// boundary rejects NULL, malformed, or mismatched proof data.
fn migrate_v16_checked_final_copy_payload(conn: &Connection) -> Result<(), DbError> {
    let has_finalizations: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master
             WHERE type='table' AND name='form_finalizations'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !has_finalizations {
        return Ok(());
    }

    let column_names = {
        let mut stmt = conn.prepare("PRAGMA table_info(form_finalizations)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
    };

    let mut added_columns = 0usize;
    for (column, definition) in [
        ("payload_proof_json", "TEXT"),
        ("payload_proof_sha256", "TEXT"),
    ] {
        if !column_names.contains(column) {
            conn.execute(
                &format!("ALTER TABLE form_finalizations ADD COLUMN {column} {definition}"),
                [],
            )?;
            added_columns += 1;
        }
    }

    if added_columns > 0 {
        info!(
            "v16 migration: added {} checked Final Copy proof columns",
            added_columns
        );
    }
    Ok(())
}

/// Add raw editor persistence and immutable rule-evaluation snapshots.
///
/// Raw input remains separate from `data_json`, which continues to hold the
/// last canonical typed draft during migration. Finalizations and explicit
/// ruleset migrations are append-only audit records.
fn migrate_v15_form_rule_state(conn: &Connection) -> Result<(), DbError> {
    let has_form_drafts: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='form_drafts'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !has_form_drafts {
        return Ok(());
    }

    let column_names = {
        let mut stmt = conn.prepare("PRAGMA table_info(form_drafts)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
    };

    let mut added_columns = 0usize;
    for (column, definition) in [
        ("editor_state_json", "TEXT"),
        ("storage_revision", "INTEGER NOT NULL DEFAULT 0"),
        ("rule_set_id", "TEXT"),
        ("rule_set_sha256", "TEXT"),
        ("behavior_profile", "TEXT"),
        ("active_finalization_id", "INTEGER"),
    ] {
        if !column_names.contains(column) {
            conn.execute(
                &format!("ALTER TABLE form_drafts ADD COLUMN {column} {definition}"),
                [],
            )?;
            added_columns += 1;
        }
    }

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS form_finalizations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            form_draft_id INTEGER NOT NULL,
            source_storage_revision INTEGER NOT NULL,
            rule_set_id TEXT NOT NULL,
            rule_set_sha256 TEXT NOT NULL,
            behavior_profile TEXT NOT NULL,
            input_sha256 TEXT NOT NULL,
            context_sha256 TEXT NOT NULL,
            canonical_sha256 TEXT NOT NULL,
            derived_sha256 TEXT NOT NULL,
            report_sha256 TEXT NOT NULL,
            xml_sha256 TEXT NOT NULL,
            raw_snapshot_json TEXT NOT NULL,
            canonical_json TEXT NOT NULL,
            derived_json TEXT NOT NULL,
            validation_report_json TEXT NOT NULL,
            xml_payload TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            invalidated_at TEXT,
            FOREIGN KEY (form_draft_id) REFERENCES form_drafts(id) ON DELETE CASCADE,
            UNIQUE (
                form_draft_id,
                source_storage_revision,
                rule_set_sha256,
                input_sha256,
                context_sha256
            )
        );
        CREATE INDEX IF NOT EXISTS idx_form_finalizations_draft
            ON form_finalizations(form_draft_id, created_at);

        CREATE TABLE IF NOT EXISTS form_rule_migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            form_draft_id INTEGER NOT NULL,
            from_rule_set_id TEXT,
            from_rule_set_sha256 TEXT,
            to_rule_set_id TEXT NOT NULL,
            to_rule_set_sha256 TEXT NOT NULL,
            from_snapshot_sha256 TEXT NOT NULL,
            to_snapshot_sha256 TEXT NOT NULL,
            diff_json TEXT NOT NULL,
            result TEXT NOT NULL,
            accepted_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (form_draft_id) REFERENCES form_drafts(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_form_rule_migrations_draft
            ON form_rule_migrations(form_draft_id, accepted_at);",
    )?;

    let finalization_columns = {
        let mut stmt = conn.prepare("PRAGMA table_info(form_finalizations)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
    };
    if !finalization_columns.contains("derived_sha256") {
        // Existing development rows remain readable only after the persistence
        // layer can prove a derived digest. NULL deliberately fails closed.
        conn.execute(
            "ALTER TABLE form_finalizations ADD COLUMN derived_sha256 TEXT",
            [],
        )?;
        added_columns += 1;
    }

    if added_columns > 0 {
        info!(
            "v15 migration: added {} missing form-rule state columns",
            added_columns
        );
    }
    Ok(())
}

/// Deactivate stale active Forms Set rows created by the v8/v9 broad migration
/// backfill without deleting filing history.
///
/// Only standard, active rows whose persisted source is exactly
/// `migration_backfill` participate. Manual rows, manual suppressions, and
/// custom rows are never rewritten. A generated row remains active only when
/// the profile has an unambiguous confirmed segment for that taxable year and
/// current suggestion reconciliation resolves that form to an active filing
/// obligation. This includes effective manual overrides stored on the
/// confirmed profile version.
fn migrate_v14_stale_migration_backfills(conn: &Connection) -> Result<(), DbError> {
    use crate::forms::forms_set::reconcile_forms_set_for_year;
    use crate::forms::registry::canonical_form_code;
    use crate::profile::TaxpayerProfile;
    use std::collections::{BTreeSet, HashMap};

    let table_exists = |table: &str| {
        conn.query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |_| Ok(true),
        )
        .unwrap_or(false)
    };
    if !table_exists("profiles") || !table_exists("per_year_forms") {
        return Ok(());
    }

    // Some development snapshots marked themselves current with only a
    // partial test schema. Never make a best-effort mutation against those.
    let per_year_columns = {
        let mut stmt = conn.prepare("PRAGMA table_info(per_year_forms)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<BTreeSet<_>, _>>()?
    };
    let required_columns = [
        "tin",
        "taxable_year",
        "form_code",
        "active",
        "source",
        "custom",
        "reason",
        "updated_at",
    ];
    if required_columns
        .iter()
        .any(|column| !per_year_columns.contains(*column))
    {
        tracing::warn!(
            "v14 migration: skipped stale Forms Set healing because per_year_forms is incomplete"
        );
        return Ok(());
    }

    let profiles = {
        let mut stmt = conn.prepare("SELECT tin, data_json FROM profiles")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut profiles = HashMap::new();
        for row in rows {
            let (stored_tin, data_json) = row?;
            match serde_json::from_str::<TaxpayerProfile>(&data_json) {
                Ok(profile) => {
                    profiles.insert(profile.tin.full(), profile.clone());
                    profiles.insert(stored_tin, profile);
                }
                Err(error) => {
                    tracing::warn!(
                        tin = %crate::logging::tin_for_log(&stored_tin),
                        %error,
                        "v14 migration: profile JSON could not be resolved; generated rows fail closed"
                    );
                }
            }
        }
        profiles
    };

    let candidates = {
        let mut stmt = conn.prepare(
            "SELECT id, tin, taxable_year, form_code
             FROM per_year_forms
             WHERE active = 1 AND source = 'migration_backfill' AND custom = 0",
        )?;
        stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u16>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };

    let mut resolved_years = HashMap::<(String, u16), (bool, BTreeSet<String>)>::new();
    let mut deactivated = 0usize;
    for (id, tin, taxable_year, form_code) in candidates {
        let cache_key = (tin.clone(), taxable_year);
        let (has_confirmed_evidence, active_codes) =
            resolved_years.entry(cache_key).or_insert_with(|| {
                let Some(profile) = profiles.get(&tin) else {
                    return (false, BTreeSet::new());
                };
                let resolved = profile.resolve_tax_profile_for_year(taxable_year);
                if resolved.has_blocking_issues() || resolved.effective_segments.is_empty() {
                    return (false, BTreeSet::new());
                }

                let suggestions = crate::integration::validation::form_suggestions_for_profile_year(
                    profile,
                    taxable_year,
                );
                let reconciled = reconcile_forms_set_for_year(taxable_year, None, &suggestions);
                let active_codes = reconciled
                    .forms_set
                    .entries
                    .into_iter()
                    .filter(|entry| entry.is_filing_active())
                    .map(|entry| canonical_form_code(&entry.form_code))
                    .collect();
                (true, active_codes)
            });

        if active_codes.contains(&canonical_form_code(&form_code)) {
            continue;
        }

        let reason = if *has_confirmed_evidence {
            NO_LONGER_VALID_MIGRATION_SUGGESTION_REASON
        } else {
            NO_CONFIRMED_PROFILE_EVIDENCE_REASON
        };
        conn.execute(
            "UPDATE per_year_forms
             SET active = 0, reason = ?1, updated_at = datetime('now')
             WHERE id = ?2 AND active = 1 AND source = 'migration_backfill' AND custom = 0",
            rusqlite::params![reason, id],
        )?;
        deactivated += 1;
    }

    if deactivated > 0 {
        info!(
            "v14 migration: deactivated {} stale generated Forms Set rows without deleting history",
            deactivated
        );
    }
    Ok(())
}

/// Convert undated migration backfills from the early v12 `Confirmed` state
/// to the explicit fail-closed `NeedsReview` state.
///
/// This migration changes profile JSON only. Existing user-owned Forms Sets
/// are intentionally left untouched.
fn migrate_v13_profile_version_review_status(conn: &Connection) -> Result<(), DbError> {
    use crate::profile::TaxpayerProfile;

    let rows = {
        let mut stmt = conn.prepare("SELECT id, data_json FROM profiles")?;
        stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };

    let mut normalized = 0usize;
    for (id, data_json) in rows {
        let mut profile: TaxpayerProfile = match serde_json::from_str(&data_json) {
            Ok(profile) => profile,
            Err(error) => {
                tracing::warn!(
                    profile_id = id,
                    %error,
                    "v13 migration: profile JSON could not be normalized"
                );
                continue;
            }
        };
        if !profile.normalize_profile_version_review_statuses() {
            continue;
        }

        conn.execute(
            "UPDATE profiles SET data_json = ?1 WHERE id = ?2",
            rusqlite::params![serde_json::to_string(&profile)?, id],
        )?;
        normalized += 1;
    }

    if normalized > 0 {
        info!(
            "v13 migration: moved {} undated profile versions to NeedsReview",
            normalized
        );
    }
    Ok(())
}

/// Persist one compatibility profile-version record for legacy profile JSON.
///
/// This is deliberately a one-time migration rather than a resolver fallback.
/// A reliable business start date becomes the effective start. Otherwise the
/// version is retained as `NeedsReview` and resolution remains fail-closed.
/// Existing `per_year_forms` rows are left untouched.
fn migrate_v12_profile_version_ledger(conn: &Connection) -> Result<(), DbError> {
    use crate::profile::TaxpayerProfile;

    let rows = {
        let mut stmt = conn.prepare("SELECT id, data_json FROM profiles")?;
        stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };

    let mut backfilled = 0usize;
    for (id, data_json) in rows {
        let mut profile: TaxpayerProfile = match serde_json::from_str(&data_json) {
            Ok(profile) => profile,
            Err(error) => {
                tracing::warn!(
                    profile_id = id,
                    %error,
                    "v12 migration: profile JSON could not be backfilled"
                );
                continue;
            }
        };
        if !profile.profile_versions.is_empty() {
            continue;
        }

        profile.ensure_profile_version_ledger();
        conn.execute(
            "UPDATE profiles SET data_json = ?1 WHERE id = ?2",
            rusqlite::params![serde_json::to_string(&profile)?, id],
        )?;
        backfilled += 1;
    }

    if backfilled > 0 {
        info!(
            "v12 migration: persisted profile-version ledgers for {} legacy profiles",
            backfilled
        );
    }
    Ok(())
}

/// Add auditable suggestion provenance and explicit conflict state to `per_year_forms`.
///
/// Each addition is checked independently because early development builds may contain
/// only a subset of the columns. Existing rows default to `resolved`, preserving their
/// established manual/generated decision while new conflicts fail closed.
fn migrate_v11_forms_set_provenance(conn: &Connection) -> Result<(), DbError> {
    let has_per_year_forms: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='per_year_forms'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !has_per_year_forms {
        return Ok(());
    }

    let column_names = {
        let mut stmt = conn.prepare("PRAGMA table_info(per_year_forms)")?;
        stmt.query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?
    };

    let mut added_columns = 0usize;
    for (column, definition) in [
        ("source_reference", "TEXT"),
        ("effective_from", "TEXT"),
        ("effective_until", "TEXT"),
        ("review_status", "TEXT NOT NULL DEFAULT 'resolved'"),
        ("conflict_json", "TEXT"),
    ] {
        if !column_names.contains(column) {
            conn.execute(
                &format!("ALTER TABLE per_year_forms ADD COLUMN {column} {definition}"),
                [],
            )?;
            added_columns += 1;
        }
    }

    if added_columns > 0 {
        info!(
            "v11 migration: added {} missing Forms Set provenance columns",
            added_columns
        );
    }
    Ok(())
}

/// v4 data migration: promote legacy compat boolean flags out of stored profile JSON.
///
/// Reads the old field names directly from the raw `serde_json::Value` because
/// the compat fields have been removed from `TaxpayerProfile`. Promotes:
/// - `opted_for_8_percent_flat_rate: true` → appends `TaxElectionHistory(EightPercent)`
/// - `imap_enabled: true` → sets `email_tracking_enabled = true`
///
/// Both transformations are idempotent.
fn migrate_v4_compat_fields(conn: &Connection) -> Result<(), DbError> {
    use crate::profile::{IncomeTaxElection, TaxElectionHistory, TaxpayerProfile};
    use chrono::Datelike as _;

    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, data_json FROM profiles")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(DbError::Sqlite)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DbError::Sqlite)?
    };

    for (id, data_json) in rows {
        // Parse compat flags from raw JSON (the fields no longer exist on the typed struct)
        let raw: serde_json::Value = match serde_json::from_str(&data_json) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("v4 migration: failed to parse profile id={}: {}", id, e);
                continue;
            }
        };

        let opted_8pct = raw
            .get("opted_for_8_percent_flat_rate")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let imap_enabled_compat = raw
            .get("imap_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if !opted_8pct && !imap_enabled_compat {
            continue;
        }

        let mut profile: TaxpayerProfile = match serde_json::from_str(&data_json) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(
                    "v4 migration: failed to deserialize profile id={}: {}",
                    id,
                    e
                );
                continue;
            }
        };

        let mut dirty = false;

        // Promote 8% compat flag
        if opted_8pct && profile.tax_elections.is_empty() {
            let retroactive_year = profile
                .business_start_date
                .map(|d| d.year() as u16)
                .unwrap_or_else(|| {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default();
                    let approx_year = (now.as_secs() / 31_557_600 + 1970) as u16;
                    approx_year.saturating_sub(1)
                });

            profile.tax_elections.push(TaxElectionHistory {
                taxable_year: retroactive_year,
                election: IncomeTaxElection::EightPercent,
                elected_at: chrono::NaiveDateTime::new(
                    chrono::NaiveDate::from_ymd_opt(retroactive_year as i32, 4, 15)
                        .unwrap_or_default(),
                    chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap_or_default(),
                ),
                source_form: "legacy_compat_migration_v4".into(),
            });
            tracing::info!(
                "v4 migration: promoted 8% election for profile id={} (year {})",
                id,
                retroactive_year
            );
            dirty = true;
        }

        // Promote imap_enabled compat flag
        if imap_enabled_compat && !profile.email_tracking_enabled {
            profile.email_tracking_enabled = true;
            tracing::info!(
                "v4 migration: promoted email_tracking_enabled for profile id={}",
                id
            );
            dirty = true;
        }

        if dirty {
            let updated_json =
                serde_json::to_string(&profile).map_err(|e| DbError::Other(e.to_string()))?;
            conn.execute(
                "UPDATE profiles SET data_json = ?1 WHERE id = ?2",
                rusqlite::params![updated_json, id],
            )
            .map_err(DbError::Sqlite)?;
        }
    }

    Ok(())
}

/// v5 data migration: add `period_key` column and backfill from the existing `quarter` column.
///
/// Uses form_code to determine the correct period format:
/// - Monthly forms (1601C, 0619E, 0619F, etc.) → `M{quarter:02}` (quarter holds month)
/// - Quarterly forms (2551Q, 1701Q, etc.) → `Q{quarter}`
/// - Annual/NULL quarter → `A`
fn migrate_v5_backfill_period_key(conn: &Connection) -> Result<(), DbError> {
    // Check if form_drafts table exists (some test scenarios skip v1)
    let has_form_drafts: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='form_drafts'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);

    if !has_form_drafts {
        return Ok(());
    }

    // Idempotent column addition: check PRAGMA table_info for `period_key`
    let has_period_key: bool = {
        let mut stmt = conn.prepare("PRAGMA table_info(form_drafts)")?;
        let col_names: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(DbError::Sqlite)?
            .filter_map(|r| r.ok())
            .collect();
        col_names.iter().any(|name| name == "period_key")
    };

    if !has_period_key {
        conn.execute_batch(
            "ALTER TABLE form_drafts ADD COLUMN period_key TEXT;
             CREATE INDEX IF NOT EXISTS idx_form_drafts_period_key
                 ON form_drafts(tin, form_code, taxable_year, period_key);",
        )?;
        info!("v5 migration: added period_key column to form_drafts");
    }

    // Monthly form codes that repurpose `quarter` as month
    let monthly_forms = [
        "1601C", "1601E", "1601F", "0619E", "0619F", "1600", "1600WP", "1602", "2550M", "2551M",
        "2200A", "2200AN", "2200M", "2200P", "2200T",
    ];
    let annual_forms = [
        "1604CF", "1604E", "1700", "1701", "1701A", "1701MS", "1702", "1702RT", "1702EX", "1702MX",
    ];
    let open_ended_forms = ["0605", "2000"];

    let rows: Vec<(i64, String, Option<i64>)> = {
        let mut stmt = conn
            .prepare("SELECT id, form_code, quarter FROM form_drafts WHERE period_key IS NULL")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                ))
            })
            .map_err(DbError::Sqlite)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DbError::Sqlite)?
    };

    let count = rows.len();

    for (id, form_code, quarter_opt) in rows {
        let period_key = match quarter_opt {
            Some(q) => {
                if open_ended_forms.iter().any(|m| *m == form_code) {
                    format!("O{}", q.max(1))
                } else if annual_forms.iter().any(|m| *m == form_code) {
                    "A".to_string()
                } else if monthly_forms.iter().any(|m| *m == form_code) {
                    format!("M{q:02}")
                } else {
                    format!("Q{}", q.clamp(1, 4))
                }
            }
            None => "A".to_string(),
        };

        conn.execute(
            "UPDATE form_drafts SET period_key = ?1 WHERE id = ?2",
            rusqlite::params![period_key, id],
        )
        .map_err(DbError::Sqlite)?;
    }

    if count > 0 {
        info!("v5 migration: backfilled period_key for {} rows", count);
    }

    Ok(())
}

fn migrate_v8_per_year_forms_backfill(conn: &Connection) -> Result<(), DbError> {
    use crate::forms::forms_set::{FormSetEntry, FormSetSource};
    use crate::forms::registry::{FORM_REGISTRY, FilingFrequency, find_form};
    use crate::profile::{ManualObligationOverrideAction, TaxpayerProfile};
    use chrono::Datelike as _;

    fn frequency_to_str_local(f: &FilingFrequency) -> &'static str {
        match f {
            FilingFrequency::Quarterly => "quarterly",
            FilingFrequency::Annual => "annual",
            FilingFrequency::Monthly => "monthly",
            FilingFrequency::OpenEnded => "open_ended",
        }
    }

    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, data_json FROM profiles")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(DbError::Sqlite)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DbError::Sqlite)?
    };

    let mut backfilled_count = 0;

    for (id, data_json) in rows {
        let mut profile: TaxpayerProfile = match serde_json::from_str(&data_json) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(
                    "v8 migration: failed to deserialize profile id={}: {}",
                    id,
                    e
                );
                continue;
            }
        };

        profile.ensure_profile_version_ledger();
        let tin = profile.tin.full();
        let versions = profile.confirmed_profile_versions();
        let mut years = std::collections::BTreeSet::new();
        let current_year = chrono::Utc::now().year() as u16;
        for v in &versions {
            let start_year = v
                .effective_from
                .map(|d| d.year() as u16)
                .or_else(|| profile.business_start_date.map(|d| d.year() as u16))
                .unwrap_or(2018);
            let end_year = v
                .effective_until
                .map(|d| d.year() as u16)
                .unwrap_or(current_year);
            let end_year = end_year.max(current_year);
            for y in start_year..=end_year {
                years.insert(y);
            }
        }

        for year in years {
            let active_versions = profile.active_profile_versions_for_year(year);
            if let Some(version) = active_versions.last() {
                let mut entries = Vec::new();
                for def in FORM_REGISTRY {
                    if crate::integration::validation::registered_tax_types_allow_form(
                        version, def.code,
                    ) && crate::integration::validation::obligation_allowed_for_version_and_profile(
                        def, version, &profile, year,
                    ) {
                        entries.push(FormSetEntry::from_code(
                            def.code,
                            FormSetSource::MigrationBackfill,
                        ));
                    }
                }

                for r in &version.obligation_overrides {
                    if let Some(existing) = entries.iter_mut().find(|e| e.form_code == r.form_code)
                    {
                        match r.action {
                            ManualObligationOverrideAction::Include => {
                                existing.active = true;
                                existing.reason = Some(r.reason.clone());
                            }
                            ManualObligationOverrideAction::Exclude => {
                                existing.active = false;
                                existing.reason = Some(r.reason.clone());
                            }
                        }
                    } else {
                        let custom = find_form(&r.form_code).is_none();
                        let frequency = find_form(&r.form_code)
                            .map(|d| d.frequency.clone())
                            .unwrap_or(FilingFrequency::OpenEnded);
                        let mut entry = FormSetEntry::from_code(
                            r.form_code.clone(),
                            FormSetSource::MigrationBackfill,
                        );
                        entry.frequency = frequency;
                        entry.active = matches!(r.action, ManualObligationOverrideAction::Include);
                        entry.custom = custom;
                        entry.reason = Some(r.reason.clone());
                        entries.push(entry);
                    }
                }

                conn.execute(
                    "DELETE FROM per_year_forms WHERE tin = ?1 AND taxable_year = ?2",
                    rusqlite::params![tin, year],
                )
                .map_err(DbError::Sqlite)?;

                for entry in entries {
                    conn.execute(
                        "INSERT INTO per_year_forms
                         (tin, taxable_year, form_code, frequency, active, source, custom, reason)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        rusqlite::params![
                            tin,
                            year,
                            entry.form_code,
                            frequency_to_str_local(&entry.frequency),
                            entry.active as i64,
                            entry.source.as_str(),
                            entry.custom as i64,
                            entry.reason,
                        ],
                    )
                    .map_err(DbError::Sqlite)?;
                    backfilled_count += 1;
                }
            }
        }
    }

    if backfilled_count > 0 {
        info!(
            "v8 migration: backfilled {} forms in per_year_forms",
            backfilled_count
        );
    }

    Ok(())
}

/// v9 data migration: heal per_year_forms rows that were backfilled by v8 without
/// the `obligation_allowed_for_version_and_profile` check. This re-runs the same
/// logic as v8 but with both `registered_tax_types_allow_form` AND
/// `obligation_allowed_for_version_and_profile`, ensuring taxpayer_type, VAT,
/// deprecation, and other filters are applied. Existing manual overrides and
/// custom forms are preserved.
fn migrate_v9_per_year_forms_heal(conn: &Connection) -> Result<(), DbError> {
    use crate::forms::forms_set::{FormSetEntry, FormSetSource};
    use crate::forms::registry::{FORM_REGISTRY, FilingFrequency, find_form};
    use crate::profile::{ManualObligationOverrideAction, TaxpayerProfile};
    use chrono::Datelike as _;

    fn frequency_to_str_local(f: &FilingFrequency) -> &'static str {
        match f {
            FilingFrequency::Quarterly => "quarterly",
            FilingFrequency::Annual => "annual",
            FilingFrequency::Monthly => "monthly",
            FilingFrequency::OpenEnded => "open_ended",
        }
    }

    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, data_json FROM profiles")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(DbError::Sqlite)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(DbError::Sqlite)?
    };

    let mut healed_count = 0;

    for (_id, data_json) in rows {
        let mut profile: TaxpayerProfile = match serde_json::from_str(&data_json) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("v9 migration: failed to deserialize profile: {}", e);
                continue;
            }
        };

        profile.ensure_profile_version_ledger();
        let tin = profile.tin.full();
        let versions = profile.confirmed_profile_versions();
        let mut years = std::collections::BTreeSet::new();
        let current_year = chrono::Utc::now().year() as u16;
        for v in &versions {
            let start_year = v
                .effective_from
                .map(|d| d.year() as u16)
                .or_else(|| profile.business_start_date.map(|d| d.year() as u16))
                .unwrap_or(2018);
            let end_year = v
                .effective_until
                .map(|d| d.year() as u16)
                .unwrap_or(current_year);
            let end_year = end_year.max(current_year);
            for y in start_year..=end_year {
                years.insert(y);
            }
        }

        for year in years {
            let active_versions = profile.active_profile_versions_for_year(year);
            if let Some(version) = active_versions.last() {
                let mut entries = Vec::new();
                for def in FORM_REGISTRY {
                    if crate::integration::validation::registered_tax_types_allow_form(
                        version, def.code,
                    ) && crate::integration::validation::obligation_allowed_for_version_and_profile(
                        def, version, &profile, year,
                    ) {
                        entries.push(FormSetEntry::from_code(
                            def.code,
                            FormSetSource::MigrationBackfill,
                        ));
                    }
                }

                for r in &version.obligation_overrides {
                    if let Some(existing) = entries.iter_mut().find(|e| e.form_code == r.form_code)
                    {
                        match r.action {
                            ManualObligationOverrideAction::Include => {
                                existing.active = true;
                                existing.reason = Some(r.reason.clone());
                            }
                            ManualObligationOverrideAction::Exclude => {
                                existing.active = false;
                                existing.reason = Some(r.reason.clone());
                            }
                        }
                    } else {
                        let custom = find_form(&r.form_code).is_none();
                        let frequency = find_form(&r.form_code)
                            .map(|d| d.frequency.clone())
                            .unwrap_or(FilingFrequency::OpenEnded);
                        let mut entry = FormSetEntry::from_code(
                            r.form_code.clone(),
                            FormSetSource::MigrationBackfill,
                        );
                        entry.frequency = frequency;
                        entry.active = matches!(r.action, ManualObligationOverrideAction::Include);
                        entry.custom = custom;
                        entry.reason = Some(r.reason.clone());
                        entries.push(entry);
                    }
                }

                // Also preserve any user-added custom forms and manually deactivated standard forms from existing data
                let existing_preserved: Vec<(String, String, bool, String, Option<String>, bool)> = {
                    let mut stmt = conn.prepare(
                        "SELECT form_code, frequency, active, source, reason, custom FROM per_year_forms \
                         WHERE tin = ?1 AND taxable_year = ?2 AND (custom = 1 OR active = 0)",
                    )?;
                    let rows = stmt
                        .query_map(rusqlite::params![tin, year], |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, bool>(2)?,
                                row.get::<_, String>(3)?,
                                row.get::<_, Option<String>>(4)?,
                                row.get::<_, bool>(5)?,
                            ))
                        })
                        .map_err(DbError::Sqlite)?;
                    rows.collect::<Result<Vec<_>, _>>()
                        .map_err(DbError::Sqlite)?
                };

                for (code, freq_str, active, source_str, reason, custom) in existing_preserved {
                    if let Some(existing) = entries.iter_mut().find(|e| e.form_code == code) {
                        if !active {
                            existing.active = false;
                            existing.reason = reason;
                        }
                    } else {
                        let frequency = match freq_str.as_str() {
                            "monthly" => FilingFrequency::Monthly,
                            "quarterly" => FilingFrequency::Quarterly,
                            "annual" => FilingFrequency::Annual,
                            _ => FilingFrequency::OpenEnded,
                        };
                        let mut entry = FormSetEntry::from_code(
                            code,
                            FormSetSource::from_str_lossy(&source_str),
                        );
                        entry.frequency = frequency;
                        entry.active = active;
                        entry.custom = custom;
                        entry.reason = reason;
                        entries.push(entry);
                    }
                }

                conn.execute(
                    "DELETE FROM per_year_forms WHERE tin = ?1 AND taxable_year = ?2",
                    rusqlite::params![tin, year],
                )
                .map_err(DbError::Sqlite)?;

                for entry in entries {
                    conn.execute(
                        "INSERT INTO per_year_forms
                         (tin, taxable_year, form_code, frequency, active, source, custom, reason)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        rusqlite::params![
                            tin,
                            year,
                            entry.form_code,
                            frequency_to_str_local(&entry.frequency),
                            entry.active as i64,
                            entry.source.as_str(),
                            entry.custom as i64,
                            entry.reason,
                        ],
                    )
                    .map_err(DbError::Sqlite)?;
                    healed_count += 1;
                }
            }
        }
    }

    if healed_count > 0 {
        info!(
            "v9 migration: healed {} forms in per_year_forms with correct obligation filtering",
            healed_count
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    type FormsSetMigrationRow = (
        String,
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
    );

    /// Helper: opens an unencrypted in-memory SQLite connection for testing.
    fn test_conn() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    /// A current database reads as the current version by its schema alone:
    /// a migration that adds a table or a column needs its line in
    /// `SHAPE_MARKS` (one that only moves data must be safe to run twice, and
    /// then this expects the newest mark instead).
    #[test]
    fn the_schema_of_a_current_database_reads_as_the_current_version() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        assert_eq!(version_by_shape(&conn).unwrap(), CURRENT_MIGRATION_VERSION);
        let versions: Vec<i32> = SHAPE_MARKS.iter().map(|mark| mark.0).collect();
        assert!(
            versions.windows(2).all(|pair| pair[0] > pair[1]),
            "newest first"
        );
        assert!(
            versions
                .iter()
                .all(|v| (2..=CURRENT_MIGRATION_VERSION).contains(v))
        );
    }

    /// No mark says 1 (the legacy file); then, each mark added in turn, the
    /// newest one is the version.
    #[test]
    fn the_newest_mark_in_a_schema_is_its_version() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE profiles (id INTEGER PRIMARY KEY, tin TEXT, data_json TEXT);",
        )
        .unwrap();
        assert_eq!(version_by_shape(&conn).unwrap(), 1);
        for (expected, sql) in [
            (7, "CREATE TABLE per_year_forms (id INTEGER PRIMARY KEY);"),
            (
                10,
                "CREATE TABLE profile_calendar_links (id INTEGER PRIMARY KEY);",
            ),
            (
                18,
                "CREATE TABLE inbox_oauth_tokens (email TEXT PRIMARY KEY);",
            ),
            (
                19,
                "CREATE TABLE amendment_snapshots (id INTEGER PRIMARY KEY);",
            ),
            (20, "CREATE TABLE taxpayers (tin_root TEXT PRIMARY KEY);"),
            (
                21,
                "CREATE TABLE legacy_filed_returns (id INTEGER PRIMARY KEY);",
            ),
            (22, "ALTER TABLE taxpayers ADD COLUMN pin_hash TEXT;"),
            (23, "CREATE TABLE year_facts (tin TEXT);"),
            (24, "CREATE TABLE setups (id INTEGER PRIMARY KEY);"),
            (
                25,
                "CREATE TABLE receipt_mail_messages (receipt_id INTEGER PRIMARY KEY);",
            ),
        ] {
            conn.execute_batch(sql).unwrap();
            assert_eq!(version_by_shape(&conn).unwrap(), expected, "{sql}");
        }
        conn.execute_batch(
            "CREATE TABLE submission_receipts (id INTEGER PRIMARY KEY);
             ALTER TABLE submission_receipts ADD COLUMN content_key TEXT;",
        )
        .unwrap();
        assert_eq!(version_by_shape(&conn).unwrap(), 26);
        conn.execute_batch(
            "ALTER TABLE submission_receipts ADD COLUMN auth_trusted_header INTEGER;",
        )
        .unwrap();
        assert_eq!(version_by_shape(&conn).unwrap(), 28);
    }

    #[test]
    fn v28_adds_authentication_evidence_columns_once_and_leaves_existing_rows_null() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        let columns: std::collections::BTreeSet<String> = conn
            .prepare("PRAGMA table_info(submission_receipts)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for column in [
            "auth_trusted_header",
            "auth_dkim_result",
            "auth_dkim_domain",
            "auth_dkim_aligned",
            "auth_spf_result",
            "auth_spf_domain",
            "auth_spf_aligned",
            "auth_dmarc_result",
            "auth_dmarc_domain",
            "auth_dmarc_aligned",
        ] {
            assert!(columns.contains(column), "missing {column}");
        }
        conn.execute(
            "INSERT INTO submission_receipts
             (filename, tin, form_type, period, received_date, received_time, raw_text)
             VALUES ('legacy.xml', '00012345300000', '1601C', '102026', '2026-11-13', '15:13:00', 'legacy receipt')",
            [],
        )
        .unwrap();
        migrate_v28_receipt_authentication(&conn).unwrap();
        let trusted: Option<i64> = conn
            .query_row(
                "SELECT auth_trusted_header FROM submission_receipts WHERE filename = 'legacy.xml'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(trusted, None, "no evidence is invented for a pre-v28 row");
    }

    #[test]
    fn v29_adds_bounded_receipt_mail_recheck_columns_once() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        let columns: std::collections::BTreeSet<String> = conn
            .prepare("PRAGMA table_info(receipt_mail_messages)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for column in ["recheck_count", "last_body_read_at", "auth_rule_version"] {
            assert!(columns.contains(column), "missing {column}");
        }
        migrate_v29_receipt_mail_rechecks(&conn).unwrap();
    }

    #[test]
    fn v30_adds_the_account_confirmation_schema_once() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        for table in ["account_confirmation_feed_state", "account_confirmations"] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
        let receipt_columns: std::collections::BTreeSet<String> = conn
            .prepare("PRAGMA table_info(submission_receipts)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(receipt_columns.contains("receipt_source"));
        let feed_columns: std::collections::BTreeSet<String> = conn
            .prepare("PRAGMA table_info(account_confirmation_feed_state)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(feed_columns.contains("walk_seen_cursors"));
        assert!(feed_columns.contains("walk_cursor_failures"));
        conn.execute(
            "INSERT INTO submission_receipts
             (filename, tin, form_type, period, received_date, received_time, raw_text)
             VALUES ('legacy.xml', '00012345300000', '1601C', '102026', '2026-11-13', '15:13:00', 'legacy receipt')",
            [],
        )
        .unwrap();
        let source: String = conn
            .query_row(
                "SELECT receipt_source FROM submission_receipts WHERE filename = 'legacy.xml'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(source, "bir_email");
        migrate_v30_account_confirmations(&conn).unwrap();
    }

    /// A letter kept before Mail stays as it was: the account's own, no test
    /// letter, read, and nothing to tell the server.
    #[test]
    fn v32_keeps_every_letter_and_adds_the_mail_of_an_account() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch(
            "DROP TABLE account_mail;
             ALTER TABLE account_confirmations DROP COLUMN access;
             ALTER TABLE account_confirmations DROP COLUMN test;
             ALTER TABLE account_confirmations DROP COLUMN is_new;
             ALTER TABLE account_confirmations DROP COLUMN read_unsent;
             ALTER TABLE account_confirmations DROP COLUMN amended;
             INSERT INTO account_confirmations
                (server_url, account_key, id, profile_id, tin, received_at, stored_at,
                 size_bytes, ticket, match_state, matched_return_key, raw_mail)
             VALUES ('server', 'account', 'letter-1', 'row-1', '000-123-453-00000', 100, 101,
                 5, 'ticket-1', 'matched', 'form_draft:1', x'6d61696c');
             PRAGMA user_version = 31;",
        )
        .unwrap();
        for _ in 0..2 {
            migrate_database(&conn).unwrap();
            let version: i32 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, 32);
            let letter: (String, i64, i64, i64, Option<i64>, String, Vec<u8>) = conn
                .query_row(
                    "SELECT access, test, is_new, read_unsent, amended, match_state, raw_mail
                     FROM account_confirmations WHERE id = 'letter-1'",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(
                letter,
                (
                    "own".into(),
                    0,
                    0,
                    0,
                    None,
                    "matched".into(),
                    b"mail".to_vec()
                )
            );
            assert!(table_exists(&conn, "account_mail").unwrap());
        }
    }

    /// A copy of a current database that lost its `user_version` (what
    /// `sqlcipher_export` leaves: every restore and every backup archive of
    /// the encrypted build) is not migrated again from the start: the forms a
    /// person set for a year stay as they set them. Before, the v8 and v9
    /// backfills replaced them with generated rows.
    #[test]
    fn a_copy_that_lost_its_version_keeps_what_the_person_set() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();

        let profile_json = serde_json::json!({
            "id": 1,
            "full_name": "Juana Santos",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "QC",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "test@example.com",
            "default_form_type": "2551Q",
            "taxpayer_type": "Individual",
            "is_vat_registered": false,
            "compliance_source_mode": "CorVersioned",
            "profile_versions": [
                {
                    "id": "v1",
                    "label": "Version 1",
                    "status": "Confirmed",
                    "source": "ManualCor",
                    "effective_from": "2026-01-01",
                    "effective_until": null,
                    "cor": {},
                    "registered_tax_types": ["IncomeTax", "PercentageTax"],
                    "taxpayer_type": "Individual",
                    "is_vat_registered": false,
                    "obligation_overrides": []
                }
            ]
        })
        .to_string();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["000-123-453-00000", profile_json],
        )
        .unwrap();
        // What the person set for 2026: one form on, one generated form off.
        conn.execute_batch(
            "INSERT INTO per_year_forms (tin, taxable_year, form_code, frequency, active, source, custom, reason)
             VALUES ('00012345300000', 2026, '1701', 'annual', 1, 'manual', 0, 'Added by hand'),
                    ('00012345300000', 2026, '2551Q', 'quarterly', 0, 'manual', 0, 'Turned off by hand');",
        )
        .unwrap();
        // One open as a current database, so what follows is only the lost version.
        migrate_database(&conn).unwrap();
        let picture = |conn: &Connection| -> Vec<(i64, String, i64, String, Option<String>)> {
            conn.prepare(
                "SELECT id, form_code, active, source, reason FROM per_year_forms ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        let profile = |conn: &Connection| -> String {
            conn.query_row("SELECT data_json FROM profiles", [], |row| row.get(0))
                .unwrap()
        };
        let (forms_before, profile_before) = (picture(&conn), profile(&conn));
        assert_eq!(forms_before.len(), 2);

        conn.pragma_update(None, "user_version", 0i32).unwrap();
        migrate_database(&conn).unwrap();

        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);
        assert_eq!(picture(&conn), forms_before, "the forms set for the year");
        assert_eq!(profile(&conn), profile_before, "the profile as stored");
    }

    #[test]
    fn test_fresh_db_migrates_to_current_version() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);
    }

    #[test]
    fn test_fresh_db_creates_all_tables() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();

        let tables = [
            "profiles",
            "submissions",
            "form_drafts",
            "submission_receipts",
            "job_queue",
            "settings",
            "bir_notices",
            "data_providers",
            "per_year_forms",
            "profile_calendar_links",
            "profile_calendar_events",
            "form_finalizations",
            "form_rule_migrations",
            "inbox_oauth_tokens",
            "taxpayers",
            "form_templates",
        ];
        for table in tables {
            let exists: bool = conn
                .query_row(
                    &format!(
                        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='{}'",
                        table
                    ),
                    [],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            assert!(exists, "Table '{}' should exist after migration", table);
        }
    }

    #[test]
    fn test_v15_adds_versioned_editor_and_finalization_state() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();

        let form_draft_columns = {
            let mut stmt = conn.prepare("PRAGMA table_info(form_drafts)").unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<std::collections::BTreeSet<_>, _>>()
                .unwrap()
        };
        for column in [
            "editor_state_json",
            "storage_revision",
            "rule_set_id",
            "rule_set_sha256",
            "behavior_profile",
            "active_finalization_id",
        ] {
            assert!(
                form_draft_columns.contains(column),
                "missing v15 form_drafts column {column}"
            );
        }

        // The healer must remain safe after user_version has already advanced.
        migrate_v15_form_rule_state(&conn).unwrap();
        let finalization_tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table'
                   AND name IN ('form_finalizations', 'form_rule_migrations')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(finalization_tables, 2);

        let finalization_columns = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(form_finalizations)")
                .unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<std::collections::BTreeSet<_>, _>>()
                .unwrap()
        };
        assert!(finalization_columns.contains("derived_sha256"));
    }

    #[test]
    fn test_v16_adds_checked_final_copy_proof_columns_idempotently() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        migrate_v16_checked_final_copy_payload(&conn).unwrap();

        let finalization_columns = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(form_finalizations)")
                .unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<std::collections::BTreeSet<_>, _>>()
                .unwrap()
        };

        assert!(finalization_columns.contains("payload_proof_json"));
        assert!(finalization_columns.contains("payload_proof_sha256"));
    }

    #[test]
    fn test_v17_adds_exact_rule_identity_columns_without_inference() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE form_drafts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                rule_set_id TEXT,
                rule_set_sha256 TEXT,
                behavior_profile TEXT
            );
            INSERT INTO form_drafts (
                rule_set_id,
                rule_set_sha256,
                behavior_profile
            ) VALUES (
                '2550q-v2024',
                'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
                'filing_safe'
            );
            PRAGMA user_version = 16;",
        )
        .unwrap();

        migrate_database(&conn).unwrap();
        migrate_v17_exact_form_rule_identity(&conn).unwrap();

        let expected_columns = [
            (
                "form_drafts",
                &[
                    "rule_set_form_code",
                    "rule_set_form_revision",
                    "rule_set_official_package_version",
                ][..],
            ),
            (
                "form_finalizations",
                &[
                    "rule_set_form_code",
                    "rule_set_form_revision",
                    "rule_set_official_package_version",
                ][..],
            ),
            (
                "form_rule_migrations",
                &[
                    "from_rule_set_form_code",
                    "from_rule_set_form_revision",
                    "from_rule_set_official_package_version",
                    "to_rule_set_form_code",
                    "to_rule_set_form_revision",
                    "to_rule_set_official_package_version",
                ][..],
            ),
        ];
        for (table, required_columns) in expected_columns {
            let column_names = {
                let mut stmt = conn
                    .prepare(&format!("PRAGMA table_info({table})"))
                    .unwrap();
                stmt.query_map([], |row| row.get::<_, String>(1))
                    .unwrap()
                    .collect::<Result<std::collections::BTreeSet<_>, _>>()
                    .unwrap()
            };
            for column in required_columns {
                assert!(
                    column_names.contains(*column),
                    "missing v17 {table} column {column}"
                );
            }
        }

        let legacy_pin: (
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT rule_set_id,
                        rule_set_sha256,
                        behavior_profile,
                        rule_set_form_code,
                        rule_set_form_revision,
                        rule_set_official_package_version
                 FROM form_drafts
                 WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(legacy_pin.0, "2550q-v2024");
        assert_eq!(
            legacy_pin.1,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert_eq!(legacy_pin.2, "filing_safe");
        assert_eq!(
            (legacy_pin.3, legacy_pin.4, legacy_pin.5),
            (None, None, None)
        );
    }

    #[test]
    fn test_v18_creates_inbox_oauth_tokens_table() {
        let conn = test_conn();
        conn.execute_batch("PRAGMA user_version = 17;").unwrap();
        migrate_database(&conn).unwrap();

        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='inbox_oauth_tokens'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        assert!(exists, "v18 must create inbox_oauth_tokens");

        let columns = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(inbox_oauth_tokens)")
                .unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<std::collections::BTreeSet<_>, _>>()
                .unwrap()
        };
        for column in [
            "email",
            "imap_user",
            "access_token",
            "refresh_token",
            "updated_at",
        ] {
            assert!(columns.contains(column), "missing v18 column {column}");
        }
    }

    #[test]
    fn test_v15_preserves_legacy_draft_json_unpinned() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE form_drafts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                form_code TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                quarter INTEGER,
                period_key TEXT,
                status TEXT NOT NULL DEFAULT 'Draft',
                data_json TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(tin, form_code, taxable_year, quarter)
            );
            INSERT INTO form_drafts
                (tin, form_code, taxable_year, quarter, period_key, status, data_json)
            VALUES
                ('123456789000', '2550Q', 2026, 1, 'Q1', 'Submitted',
                 '{\"status\":\"Submitted\",\"submitted_at\":\"2026-05-10T01:02:03+00:00\"}');
            PRAGMA user_version = 14;",
        )
        .unwrap();

        migrate_database(&conn).unwrap();

        let stored: (String, Option<String>, i64, Option<String>) = conn
            .query_row(
                "SELECT data_json, editor_state_json, storage_revision, rule_set_id
                 FROM form_drafts WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            stored.0,
            "{\"status\":\"Submitted\",\"submitted_at\":\"2026-05-10T01:02:03+00:00\"}"
        );
        assert_eq!(stored.1, None);
        assert_eq!(stored.2, 0);
        assert_eq!(stored.3, None);
    }

    #[test]
    fn test_v10_forms_set_rows_gain_resolved_provenance_defaults() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(tin, taxable_year, form_code)
            );
            INSERT INTO per_year_forms
                (tin, taxable_year, form_code, frequency, active, source, custom, reason)
            VALUES
                ('123456789000', 2026, '2551Q', 'quarterly', 1, 'reviewed_cor', 0,
                 'Reviewed before provenance migration');
            PRAGMA user_version = 10;",
        )
        .unwrap();

        migrate_database(&conn).unwrap();
        let row: (String, Option<String>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT review_status, source_reference, effective_from, conflict_json
                 FROM per_year_forms WHERE form_code = '2551Q'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();

        assert_eq!(row, ("resolved".into(), None, None, None));
    }

    #[test]
    fn test_current_version_heals_partial_forms_set_schema_without_losing_data() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                source_reference TEXT,
                UNIQUE(tin, taxable_year, form_code)
            );
            INSERT INTO per_year_forms
                (tin, taxable_year, form_code, frequency, active, source, custom, reason,
                 source_reference)
            VALUES
                ('27447643300000', 2026, '2551Q', 'quarterly', 1, 'reviewed_cor', 0,
                 'Existing reviewed decision', 'cor-document-1');
            PRAGMA user_version = 13;",
        )
        .unwrap();

        migrate_database(&conn).unwrap();
        migrate_database(&conn).unwrap();

        let row: FormsSetMigrationRow = conn
            .query_row(
                "SELECT tin, taxable_year, form_code, reason, source_reference,
                        effective_from, effective_until, review_status, conflict_json
                 FROM per_year_forms WHERE form_code = '2551Q'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                    ))
                },
            )
            .unwrap();

        assert_eq!(
            row,
            (
                "27447643300000".to_string(),
                2026,
                "2551Q".to_string(),
                "Existing reviewed decision".to_string(),
                Some("cor-document-1".to_string()),
                None,
                None,
                "resolved".to_string(),
                None,
            )
        );
    }

    #[test]
    fn test_v12_persists_legacy_profile_ledgers_without_touching_forms_sets() {
        use crate::profile::{TaxProfileVersionSource, TaxProfileVersionStatus, TaxpayerProfile};
        use chrono::NaiveDate;

        fn legacy_profile_json(
            full_name: &str,
            tin_segment: &str,
            business_start_date: Option<&str>,
        ) -> String {
            serde_json::json!({
                "id": null,
                "full_name": full_name,
                "tin": {
                    "segment1": tin_segment,
                    "segment2": "456",
                    "segment3": "789",
                    "branch": "000"
                },
                "rdo_code": "039",
                "line_of_business": "Consulting",
                "registered_address": "Quezon City",
                "zip_code": "1100",
                "phone": "09170000000",
                "email": "profile@example.com",
                "default_form_type": "2551Q",
                "taxpayer_type": "Individual",
                "is_vat_registered": false,
                "business_start_date": business_start_date,
                "compliance_source_mode": "CorVersioned"
            })
            .to_string()
        }

        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                reason TEXT
            );
            INSERT INTO per_year_forms (tin, taxable_year, form_code, reason)
            VALUES ('111456789000', 2026, '2551Q', 'User-owned decision');
            PRAGMA user_version = 11;",
        )
        .unwrap();

        let dated_json = legacy_profile_json("Dated Legacy", "111", Some("2020-04-15"));
        let undated_json = legacy_profile_json("Undated Legacy", "222", None);
        let mut already_versioned: TaxpayerProfile = serde_json::from_str(&legacy_profile_json(
            "Already Versioned",
            "333",
            Some("2021-01-01"),
        ))
        .unwrap();
        already_versioned.ensure_profile_version_ledger();
        already_versioned.profile_versions[0].id = "existing-version".to_string();
        let already_versioned_json = serde_json::to_string(&already_versioned).unwrap();

        for (tin, data_json) in [
            ("111456789000", dated_json),
            ("222456789000", undated_json),
            ("333456789000", already_versioned_json.clone()),
        ] {
            conn.execute(
                "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                rusqlite::params![tin, data_json],
            )
            .unwrap();
        }

        migrate_database(&conn).unwrap();

        let load_profile = |tin: &str| -> TaxpayerProfile {
            let json: String = conn
                .query_row(
                    "SELECT data_json FROM profiles WHERE tin = ?1",
                    [tin],
                    |row| row.get(0),
                )
                .unwrap();
            serde_json::from_str(&json).unwrap()
        };

        let dated = load_profile("111456789000");
        assert_eq!(dated.profile_versions.len(), 1);
        let dated_version = &dated.profile_versions[0];
        assert_eq!(
            dated_version.source,
            TaxProfileVersionSource::MigrationBackfill
        );
        assert_eq!(dated_version.status, TaxProfileVersionStatus::Confirmed);
        assert_eq!(
            dated_version.effective_from,
            NaiveDate::from_ymd_opt(2020, 4, 15)
        );
        assert!(!dated_version.needs_effective_date_review);

        let undated = load_profile("222456789000");
        assert_eq!(undated.profile_versions.len(), 1);
        let undated_version = &undated.profile_versions[0];
        assert_eq!(
            undated_version.source,
            TaxProfileVersionSource::MigrationBackfill
        );
        assert_eq!(undated_version.status, TaxProfileVersionStatus::NeedsReview);
        assert_eq!(undated_version.effective_from, None);
        assert!(undated_version.needs_effective_date_review);

        let stored_versioned_json: String = conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '333456789000'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored_versioned_json, already_versioned_json);

        let forms_row: (String, i64, String, String) = conn
            .query_row(
                "SELECT tin, taxable_year, form_code, reason FROM per_year_forms",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            forms_row,
            (
                "111456789000".to_string(),
                2026,
                "2551Q".to_string(),
                "User-owned decision".to_string()
            )
        );

        let before_second_run: Vec<String> = {
            let mut statement = conn
                .prepare("SELECT data_json FROM profiles ORDER BY tin")
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        migrate_database(&conn).unwrap();
        let after_second_run: Vec<String> = {
            let mut statement = conn
                .prepare("SELECT data_json FROM profiles ORDER BY tin")
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(before_second_run, after_second_run);
        assert_eq!(dated.profile_versions[0].id, "legacy-current-profile");
        assert_eq!(undated.profile_versions[0].id, "legacy-current-profile");
    }

    #[test]
    fn test_v13_normalizes_undated_confirmed_backfill_without_touching_forms_sets() {
        use crate::profile::{TaxProfileVersionStatus, TaxpayerProfile};

        let mut profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Undated Versioned Legacy",
            "tin": {
                "segment1": "444",
                "segment2": "456",
                "segment3": "789",
                "branch": "000"
            },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "Quezon City",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "profile@example.com",
            "default_form_type": "2551Q",
            "taxpayer_type": "Individual",
            "is_vat_registered": false,
            "business_start_date": null,
            "compliance_source_mode": "CorVersioned"
        }))
        .unwrap();
        profile.ensure_profile_version_ledger();
        profile.profile_versions[0].status = TaxProfileVersionStatus::Confirmed;
        let legacy_v12_json = serde_json::to_string(&profile).unwrap();

        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                reason TEXT
            );
            INSERT INTO per_year_forms (tin, taxable_year, form_code, reason)
            VALUES ('444456789000', 2026, '2551Q', 'Manual include survives review migration');
            PRAGMA user_version = 12;",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["444456789000", legacy_v12_json],
        )
        .unwrap();

        migrate_database(&conn).unwrap();

        let migrated_json: String = conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '444456789000'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let migrated: TaxpayerProfile = serde_json::from_str(&migrated_json).unwrap();
        assert_eq!(
            migrated.profile_versions[0].status,
            TaxProfileVersionStatus::NeedsReview
        );
        assert!(migrated.profile_versions[0].needs_effective_date_review);
        assert!(migrated.confirmed_profile_versions().is_empty());

        let forms_row: (String, i64, String, String) = conn
            .query_row(
                "SELECT tin, taxable_year, form_code, reason FROM per_year_forms",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            forms_row,
            (
                "444456789000".to_string(),
                2026,
                "2551Q".to_string(),
                "Manual include survives review migration".to_string(),
            )
        );
    }

    #[test]
    fn test_v14_deactivates_only_stale_generated_rows_and_preserves_filing_history() {
        let conn = test_conn();
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                source_reference TEXT,
                effective_from TEXT,
                effective_until TEXT,
                review_status TEXT NOT NULL DEFAULT 'resolved',
                conflict_json TEXT,
                UNIQUE(tin, taxable_year, form_code)
            );
            CREATE TABLE form_drafts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                form_code TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                quarter INTEGER,
                status TEXT NOT NULL,
                data_json TEXT NOT NULL
            );
            PRAGMA user_version = 13;",
        )
        .unwrap();

        let profile_json = serde_json::json!({
            "id": 1,
            "full_name": "Migration Healing Taxpayer",
            "tin": {
                "segment1": "123",
                "segment2": "456",
                "segment3": "789",
                "branch": "000"
            },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "Quezon City",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "profile@example.com",
            "default_form_type": "2551Q",
            "taxpayer_type": "Individual",
            "tax_classification": "SelfEmployed",
            "eopt_tier": "Micro",
            "is_vat_registered": false,
            "business_start_date": "2019-01-27",
            "compliance_source_mode": "CorVersioned",
            "profile_versions": [
                {
                    "id": "confirmed-2026",
                    "label": "Confirmed 2026",
                    "status": "Confirmed",
                    "source": "ManualCor",
                    "effective_from": "2026-01-01",
                    "effective_until": null,
                    "cor": {},
                    "registered_tax_types": ["IncomeTax", "PercentageTax"],
                    "taxpayer_type": "Individual",
                    "tax_classification": "SelfEmployed",
                    "eopt_tier": "Micro",
                    "is_vat_registered": false,
                    "obligation_overrides": [
                        {
                            "form_code": "1800",
                            "action": "Include",
                            "reason": "Reviewed manual include"
                        }
                    ]
                }
            ]
        })
        .to_string();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["123456789000", profile_json],
        )
        .unwrap();

        for (year, code, active, source, custom, reason) in [
            (
                2025,
                "2551Q",
                1,
                "migration_backfill",
                0,
                Some("Legacy guessed historical obligation"),
            ),
            (
                2026,
                "2551Q",
                1,
                "migration_backfill",
                0,
                Some("Valid generated obligation"),
            ),
            (
                2026,
                "1706",
                1,
                "migration_backfill",
                0,
                Some("Over-broad v8 suggestion"),
            ),
            (
                2026,
                "1701",
                1,
                "migration_backfill",
                0,
                Some("Redundant annual ITR"),
            ),
            (
                2026,
                "1701A",
                1,
                "migration_backfill",
                0,
                Some("Redundant annual ITR"),
            ),
            (
                2026,
                "1701MS",
                1,
                "migration_backfill",
                0,
                Some("Resolver-selected annual ITR"),
            ),
            (
                2026,
                "1800",
                1,
                "migration_backfill",
                0,
                Some("Legacy row backed by a manual override"),
            ),
            (2026, "1707A", 1, "manual", 0, Some("User-owned include")),
            (
                2026,
                "ACCOUNTANT-ATTACHMENT",
                1,
                "migration_backfill",
                1,
                Some("Custom row must survive"),
            ),
            (
                2026,
                "2550Q",
                0,
                "migration_backfill",
                0,
                Some("User excluded VAT form"),
            ),
        ] {
            conn.execute(
                "INSERT INTO per_year_forms
                 (tin, taxable_year, form_code, frequency, active, source, custom, reason)
                 VALUES ('123456789000', ?1, ?2, 'open_ended', ?3, ?4, ?5, ?6)",
                rusqlite::params![year, code, active, source, custom, reason],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO form_drafts
             (tin, form_code, taxable_year, quarter, status, data_json)
             VALUES ('123456789000', '2551Q', 2025, 4, 'Submitted', '{\"submitted_at\":\"2026-05-10T01:02:03+00:00\"}')",
            [],
        )
        .unwrap();

        migrate_database(&conn).unwrap();

        let stored_rows = {
            let mut stmt = conn
                .prepare(
                    "SELECT taxable_year, form_code, active, source, custom, reason
                     FROM per_year_forms
                     WHERE tin = '123456789000'
                     ORDER BY taxable_year, form_code",
                )
                .unwrap();
            stmt.query_map([], |row| {
                Ok((
                    row.get::<_, u16>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        assert_eq!(stored_rows.len(), 10, "v14 must not delete Forms Set rows");

        let find = |year, code: &str| {
            stored_rows
                .iter()
                .find(|row| row.0 == year && row.1 == code)
                .unwrap()
        };
        assert_eq!(
            (find(2025, "2551Q").2, find(2025, "2551Q").5.as_deref()),
            (false, Some(NO_CONFIRMED_PROFILE_EVIDENCE_REASON))
        );
        assert!(find(2026, "2551Q").2, "valid generated row stays active");
        assert_eq!(
            (find(2026, "1706").2, find(2026, "1706").5.as_deref()),
            (false, Some(NO_LONGER_VALID_MIGRATION_SUGGESTION_REASON))
        );
        for redundant in ["1701", "1701A"] {
            assert_eq!(
                (find(2026, redundant).2, find(2026, redundant).5.as_deref()),
                (false, Some(NO_LONGER_VALID_MIGRATION_SUGGESTION_REASON)),
                "only one annual ITR may remain active"
            );
        }
        assert!(
            find(2026, "1701MS").2,
            "the confirmed Micro profile's primary annual ITR stays active"
        );
        assert!(
            find(2026, "1800").2,
            "an effective manual profile override preserves the old migration row"
        );
        assert_eq!(find(2026, "1707A").3, "manual");
        assert!(find(2026, "1707A").2, "manual row remains active");
        assert!(find(2026, "ACCOUNTANT-ATTACHMENT").2);
        assert!(find(2026, "ACCOUNTANT-ATTACHMENT").4);
        assert_eq!(
            find(2026, "ACCOUNTANT-ATTACHMENT").5.as_deref(),
            Some("Custom row must survive")
        );
        assert!(!find(2026, "2550Q").2);
        assert_eq!(
            find(2026, "2550Q").5.as_deref(),
            Some("User excluded VAT form")
        );

        let draft: (String, String) = conn
            .query_row(
                "SELECT status, data_json FROM form_drafts
                 WHERE tin = '123456789000' AND form_code = '2551Q' AND taxable_year = 2025",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            draft,
            (
                "Submitted".into(),
                "{\"submitted_at\":\"2026-05-10T01:02:03+00:00\"}".into()
            )
        );

        // The post-version healer is deliberately safe to repeat.
        migrate_database(&conn).unwrap();
        let rows_after_second_run: Vec<(u16, String, bool, Option<String>)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT taxable_year, form_code, active, reason
                     FROM per_year_forms
                     WHERE tin = '123456789000'
                     ORDER BY taxable_year, form_code",
                )
                .unwrap();
            stmt.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        let rows_after_first_run = stored_rows
            .into_iter()
            .map(|row| (row.0, row.1, row.2, row.5))
            .collect::<Vec<_>>();
        assert_eq!(rows_after_first_run, rows_after_second_run);
    }

    #[test]
    fn test_v1_db_upgrades_to_current() {
        let conn = test_conn();

        // Simulate a v1 database: run only the first migration manually
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS submissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                form_type TEXT NOT NULL,
                period TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'draft',
                form_data TEXT NOT NULL,
                submitted_at TEXT,
                filename TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1i32).unwrap();

        // Run migrations — should apply v2 and v3
        migrate_database(&conn).unwrap();

        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);

        // Verify data_providers table from v2
        let has_dp: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='data_providers'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        assert!(
            has_dp,
            "data_providers table should exist after v2 migration"
        );

        // Verify dedup index from v3
        let has_idx: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_submissions_dedup'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        assert!(
            has_idx,
            "submissions dedup index should exist after v3 migration"
        );
    }

    #[test]
    fn test_legacy_db_runs_incremental_migrations() {
        let conn = test_conn();

        // Create a legacy (unversioned) database with profiles table but no version
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE submissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                form_type TEXT NOT NULL,
                period TEXT NOT NULL,
                status TEXT NOT NULL,
                form_data TEXT NOT NULL,
                submitted_at TEXT,
                filename TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
        )
        .unwrap();
        // user_version is 0 by default (legacy)

        migrate_database(&conn).unwrap();

        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);

        // data_providers should have been created by v2 migration
        let has_dp: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='data_providers'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        assert!(
            has_dp,
            "Legacy DB should get data_providers after incremental migration"
        );
    }

    #[test]
    fn test_v3_migration_deduplicates_existing_submissions() {
        let conn = test_conn();

        // Simulate v2 database with duplicate submissions
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE submissions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                form_type TEXT NOT NULL,
                period TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'draft',
                form_data TEXT NOT NULL,
                submitted_at TEXT,
                filename TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE data_providers (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_tin TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                name TEXT NOT NULL,
                credentials_json TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            INSERT INTO submissions (tin, form_type, period, status, form_data) VALUES ('123', '2551Q', '2024Q1', 'Draft', '{}');
            INSERT INTO submissions (tin, form_type, period, status, form_data) VALUES ('123', '2551Q', '2024Q1', 'Draft', '{}');
            INSERT INTO submissions (tin, form_type, period, status, form_data) VALUES ('123', '2551Q', '2024Q2', 'Draft', '{}');",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 2i32).unwrap();

        // Count before
        let count_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM submissions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_before, 3);

        // Run v3 migration
        migrate_database(&conn).unwrap();

        // Duplicates should be removed
        let count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM submissions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_after, 2, "Duplicate submission should be removed");
    }

    #[test]
    fn test_idempotent_migration() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        // Running migrations again should be a no-op
        migrate_database(&conn).unwrap();
        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);
    }

    #[test]
    fn test_v21_creates_legacy_filed_returns() {
        let conn = test_conn();
        conn.pragma_update(None, "user_version", 19i32).unwrap();

        migrate_database(&conn).unwrap();

        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);
        let columns = {
            let mut statement = conn
                .prepare("PRAGMA table_info(legacy_filed_returns)")
                .unwrap();
            statement
                .query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<std::collections::BTreeSet<_>, _>>()
                .unwrap()
        };
        for column in [
            "sha256",
            "tin",
            "form_identity",
            "form_id",
            "period",
            "amendment_version",
            "email_copy",
            "encrypted",
            "source_filename",
            "raw_file",
            "fields_json",
            "imported_at",
        ] {
            assert!(columns.contains(column), "missing column {column}");
        }
        // sha256 + filename dedupes a re-import of the same file, but the
        // same bytes under a different filename is a distinct record.
        conn.execute(
            "INSERT INTO legacy_filed_returns (
                sha256, tin, form_identity, period, encrypted,
                source_filename, raw_file, fields_json
             ) VALUES ('abc', '123456789000', '2551Qv2018', '2026Q1', 1,
                       'file.xml', X'01', '{}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO legacy_filed_returns (
                sha256, tin, form_identity, period, encrypted,
                source_filename, raw_file, fields_json
             ) VALUES ('abc', '123456789000', '2551Qv2018', '2026Q1', 1,
                       'file#copy.xml', X'01', '{}')",
            [],
        )
        .expect("same bytes under a new filename must insert");
        let err = conn
            .execute(
                "INSERT INTO legacy_filed_returns (
                    sha256, tin, form_identity, period, encrypted,
                    source_filename, raw_file, fields_json
                 ) VALUES ('abc', '123456789000', '2551Qv2018', '2026Q1', 1,
                           'file.xml', X'01', '{}')",
                [],
            )
            .expect_err("duplicate sha256+filename must be rejected");
        assert!(
            err.to_string().contains("UNIQUE"),
            "expected UNIQUE violation, got {err}"
        );
    }

    #[test]
    fn test_v4_promotes_8pct_compat_flag() {
        use crate::profile::{IncomeTaxElection, TaxpayerProfile};

        let conn = test_conn();

        // Run v1-v3 migrations to create the profiles table
        conn.execute_batch(
            "CREATE TABLE profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, tin TEXT UNIQUE NOT NULL, data_json TEXT NOT NULL);",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 3i32).unwrap();

        // Insert a legacy profile with the old compat flag set to true
        let legacy_profile_json = serde_json::json!({
            "id": 1,
            "full_name": "Test Taxpayer",
            "tin": { "segment1": "123", "segment2": "456", "segment3": "789", "branch": "000" },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "QC",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "test@example.com",
            "default_form_type": "2551Q",
            "opted_for_8_percent_flat_rate": true,   // old compat field name
            "imap_enabled": true,                     // old compat field name
            "email_tracking_enabled": false,
            "tax_elections": []
        })
        .to_string();

        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["123-456-789-000", legacy_profile_json],
        )
        .unwrap();

        // Run v4 migration
        migrate_database(&conn).unwrap();

        // Verify the profile was updated
        let updated_json: String = conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '123-456-789-000'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        let updated_profile: TaxpayerProfile = serde_json::from_str(&updated_json).unwrap();

        // 8% election should have been promoted to tax_elections
        assert!(
            !updated_profile.tax_elections.is_empty(),
            "tax_elections should have been populated by v4 migration"
        );
        assert!(
            matches!(
                updated_profile.tax_elections[0].election,
                IncomeTaxElection::EightPercent
            ),
            "election should be EightPercent"
        );
        assert_eq!(
            updated_profile.tax_elections[0].source_form,
            "legacy_compat_migration_v4"
        );

        // email_tracking should have been promoted
        assert!(
            updated_profile.email_tracking_enabled,
            "email_tracking_enabled should have been set to true"
        );
    }

    #[test]
    fn test_v8_migration_backfills_per_year_forms() {
        let conn = test_conn();

        // Initialize schema as if it is at v7
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(tin, taxable_year, form_code)
            );",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 7i32).unwrap();

        // Let's create a TaxpayerProfile with one confirmed version active in 2026.
        let profile_json = serde_json::json!({
            "id": 1,
            "full_name": "Test Taxpayer",
            "tin": { "segment1": "123", "segment2": "456", "segment3": "789", "branch": "000" },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "QC",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "test@example.com",
            "default_form_type": "2551Q",
            "taxpayer_type": "Individual",
            "is_vat_registered": false,
            "compliance_source_mode": "CorVersioned",
            "profile_versions": [
                {
                    "id": "v1",
                    "label": "Version 1",
                    "status": "Confirmed",
                    "source": "ManualCor",
                    "effective_from": "2026-01-01",
                    "effective_until": null,
                    "cor": {},
                    "registered_tax_types": ["IncomeTax", "PercentageTax"],
                    "taxpayer_type": "Individual",
                    "is_vat_registered": false,
                    "obligation_overrides": [
                        {
                            "form_code": "1701",
                            "action": "Include",
                            "reason": "Required manual include"
                        },
                        {
                            "form_code": "2551Q",
                            "action": "Exclude",
                            "reason": "Not filing monthly/quarterly percentage tax"
                        }
                    ]
                }
            ]
        })
        .to_string();

        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["123-456-789-000", profile_json],
        )
        .unwrap();

        // Run the v8 migration
        migrate_database(&conn).unwrap();

        // Check if user_version reaches the current schema.
        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);

        // Check that per_year_forms has been backfilled
        let mut stmt = conn.prepare(
            "SELECT form_code, active, reason FROM per_year_forms WHERE tin = '123456789000' AND taxable_year = 2026"
        ).unwrap();
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)? != 0,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .unwrap();

        let mut results = std::collections::HashMap::new();
        for r in rows {
            let (form, active, reason) = r.unwrap();
            results.insert(form, (active, reason));
        }

        // According to our logic:
        // - "1701" is an override to Include, so it should be active = true.
        // - "2551Q" is an override to Exclude, so it should be active = false.
        assert!(results.contains_key("1701"));
        assert!(results.get("1701").unwrap().0);
        assert_eq!(
            results.get("1701").unwrap().1.as_deref(),
            Some("Required manual include")
        );

        assert!(results.contains_key("2551Q"));
        assert!(!results.get("2551Q").unwrap().0);
        assert_eq!(
            results.get("2551Q").unwrap().1.as_deref(),
            Some("Not filing monthly/quarterly percentage tax")
        );
    }

    #[test]
    fn test_v9_migration_preserves_deactivated_standard_forms() {
        let conn = test_conn();

        // Initialize schema as if it is at v7
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(tin, taxable_year, form_code)
            );",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 8i32).unwrap();

        // Store standard form 2550Q with active = 0 and custom = 0 for year 2026
        conn.execute(
            "INSERT INTO per_year_forms (tin, taxable_year, form_code, frequency, active, source, custom, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                "123456789000",
                2026,
                "2550Q",
                "quarterly",
                0, // active = 0
                "migration_backfill",
                0, // custom = 0
                "Manually deactivated standard form"
            ],
        )
        .unwrap();

        // Insert a profile version for 2026 where 2550Q is normally active/suggested
        // e.g. a VAT registered profile
        let profile_json = serde_json::json!({
            "id": 1,
            "full_name": "VAT Taxpayer",
            "tin": { "segment1": "123", "segment2": "456", "segment3": "789", "branch": "000" },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "QC",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "test@example.com",
            "default_form_type": "2550Q",
            "taxpayer_type": "Individual",
            "is_vat_registered": true,
            "compliance_source_mode": "CorVersioned",
            "profile_versions": [
                {
                    "id": "v1",
                    "label": "Version 1",
                    "status": "Confirmed",
                    "source": "ManualCor",
                    "effective_from": "2026-01-01",
                    "effective_until": null,
                    "cor": {},
                    "registered_tax_types": ["IncomeTax", "ValueAddedTax"],
                    "taxpayer_type": "Individual",
                    "is_vat_registered": true,
                    "obligation_overrides": []
                }
            ]
        })
        .to_string();

        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["123-456-789-000", profile_json],
        )
        .unwrap();

        // Run the v9 migration (will upgrade from v7 -> v8 -> v9)
        migrate_database(&conn).unwrap();

        // Check if user_version reaches the current schema.
        let v: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, CURRENT_MIGRATION_VERSION);

        // Assert that after migration v9, 2550Q is preserved and active is still false (0)
        let mut stmt = conn.prepare(
            "SELECT form_code, active, custom, reason FROM per_year_forms WHERE tin = '123456789000' AND taxable_year = 2026 AND form_code = '2550Q'"
        ).unwrap();
        let mut rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .unwrap();

        let (form, active, custom, reason) = rows.next().unwrap().unwrap();
        assert_eq!(form, "2550Q");
        assert!(!active);
        assert!(!custom);
        assert_eq!(
            reason.as_deref(),
            Some("Manually deactivated standard form")
        );
    }

    #[test]
    fn test_v9_migration_preserves_custom_forms() {
        let conn = test_conn();

        // Initialize schema as if it is at v7
        conn.execute_batch(
            "CREATE TABLE profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT UNIQUE NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE per_year_forms (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tin TEXT NOT NULL,
                taxable_year INTEGER NOT NULL,
                form_code TEXT NOT NULL,
                frequency TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                custom INTEGER NOT NULL DEFAULT 0,
                reason TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                UNIQUE(tin, taxable_year, form_code)
            );",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 8i32).unwrap();

        // Store custom form "9999" with active = 1 and custom = 1 for year 2026
        conn.execute(
            "INSERT INTO per_year_forms (tin, taxable_year, form_code, frequency, active, source, custom, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                "123456789000",
                2026,
                "9999",
                "open_ended",
                1, // active = 1
                "user",
                1, // custom = 1
                "My custom tax form"
            ],
        )
        .unwrap();

        // Insert a profile version for 2026 where standard forms are suggested
        let profile_json = serde_json::json!({
            "id": 1,
            "full_name": "VAT Taxpayer",
            "tin": { "segment1": "123", "segment2": "456", "segment3": "789", "branch": "000" },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "QC",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "test@example.com",
            "default_form_type": "2550Q",
            "taxpayer_type": "Individual",
            "is_vat_registered": true,
            "compliance_source_mode": "CorVersioned",
            "profile_versions": [
                {
                    "id": "v1",
                    "label": "Version 1",
                    "status": "Confirmed",
                    "source": "ManualCor",
                    "effective_from": "2026-01-01",
                    "effective_until": null,
                    "cor": {},
                    "registered_tax_types": ["IncomeTax", "ValueAddedTax"],
                    "taxpayer_type": "Individual",
                    "is_vat_registered": true,
                    "obligation_overrides": []
                }
            ]
        })
        .to_string();

        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["123-456-789-000", profile_json],
        )
        .unwrap();

        // Run the v9 migration
        migrate_database(&conn).unwrap();

        // Assert that after migration v9, custom form "9999" is preserved and active is true, custom is true
        let mut stmt = conn.prepare(
            "SELECT form_code, active, custom, reason FROM per_year_forms WHERE tin = '123456789000' AND taxable_year = 2026 AND form_code = '9999'"
        ).unwrap();
        let mut rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .unwrap();

        let (form, active, custom, reason) = rows.next().unwrap().unwrap();
        assert_eq!(form, "9999");
        assert!(active);
        assert!(custom);
        assert_eq!(reason.as_deref(), Some("My custom tax form"));
    }

    /// A database as v19 left it: the current schema minus everything v20
    /// adds.
    fn v19_conn() -> Connection {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch(
            "DROP TABLE taxpayers;
             DROP TABLE form_templates;
             ALTER TABLE profiles DROP COLUMN branch_json;
             PRAGMA user_version = 19;",
        )
        .unwrap();
        conn
    }

    fn v19_profile_json(name: &str, tin: &str) -> String {
        use crate::profile::{TaxProfileVersionSource, TaxpayerProfile};
        let mut profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": name,
            "tin": {
                "segment1": &tin[0..3],
                "segment2": &tin[3..6],
                "segment3": &tin[6..9],
                "branch": &tin[9..]
            },
            "rdo_code": "039",
            "line_of_business": "Consulting",
            "registered_address": "Quezon City",
            "zip_code": "1100",
            "phone": "09170000000",
            "email": "profile@example.com",
            "default_form_type": "2551Q",
            "taxpayer_type": "Individual",
            "eopt_tier": "Micro",
            "business_start_date": "2020-04-15"
        }))
        .unwrap();
        // A confirmed COR version: D3 says it is never edited or deleted.
        profile.ensure_profile_version_ledger();
        profile.profile_versions[0].source = TaxProfileVersionSource::ManualCor;
        serde_json::to_string(&profile).unwrap()
    }

    fn all_rows(conn: &Connection, sql: &str) -> Vec<Vec<Option<String>>> {
        let mut stmt = conn.prepare(sql).unwrap();
        let columns = stmt.column_count();
        stmt.query_map([], |row| {
            (0..columns)
                .map(|index| {
                    row.get::<_, rusqlite::types::Value>(index)
                        .map(|value| match value {
                            rusqlite::types::Value::Null => None,
                            rusqlite::types::Value::Integer(v) => Some(v.to_string()),
                            rusqlite::types::Value::Real(v) => Some(v.to_string()),
                            rusqlite::types::Value::Text(v) => Some(v),
                            rusqlite::types::Value::Blob(v) => Some(format!("{v:?}")),
                        })
                })
                .collect()
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    fn v21_profile_with_credentials(
        name: &str,
        tin: &str,
        pin_hash: Option<&str>,
        totp: Option<&str>,
    ) -> String {
        let mut value: serde_json::Value =
            serde_json::from_str(&v19_profile_json(name, tin)).unwrap();
        value["profile_pin_hash"] = serde_json::json!(pin_hash);
        value["totp_secret"] = serde_json::json!(totp);
        value.to_string()
    }

    fn setting(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .unwrap()
    }

    #[test]
    fn test_v22_moves_credentials_onto_the_taxpayer_and_clears_branch_copies() {
        let conn = v19_conn();
        for (tin, pin, totp) in [
            // Head office wins over a branch for the PIN; the authenticator
            // only a branch had becomes the taxpayer's.
            ("11111111100000", Some("head-pin"), None),
            ("11111111100001", Some("branch-pin"), Some("BRANCHSECRET")),
            // No head office: the lowest TIN that has one.
            ("22222222200003", None, None),
            ("22222222200002", Some("second-pin"), None),
            // No credentials at all.
            ("33333333300000", None, None),
        ] {
            conn.execute(
                "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                rusqlite::params![tin, v21_profile_with_credentials("Owner", tin, pin, totp)],
            )
            .unwrap();
        }
        let before_versions = all_rows(
            &conn,
            "SELECT tin, json_extract(data_json, '$.profile_versions') FROM profiles ORDER BY id",
        );

        migrate_database(&conn).unwrap();

        let creds = all_rows(
            &conn,
            "SELECT tin_root, pin_hash, totp_secret FROM taxpayers ORDER BY tin_root",
        );
        let some = |v: &str| Some(v.to_string());
        assert_eq!(
            creds,
            vec![
                vec![some("111111111"), some("head-pin"), some("BRANCHSECRET")],
                vec![some("222222222"), some("second-pin"), None],
                vec![some("333333333"), None, None],
            ]
        );
        let leftovers: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM profiles
                 WHERE json_type(data_json, '$.profile_pin_hash') <> 'null'
                    OR json_type(data_json, '$.totp_secret') <> 'null'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leftovers, 0, "no branch profile keeps a credential");
        let after_versions = all_rows(
            &conn,
            "SELECT tin, json_extract(data_json, '$.profile_versions') FROM profiles ORDER BY id",
        );
        assert_eq!(before_versions, after_versions, "COR versions untouched");

        // A taxpayer's own credential wins over a branch copy that appears
        // later (heal on every startup), and the copy is still cleared.
        conn.execute(
            "UPDATE profiles SET data_json = json_set(data_json, '$.profile_pin_hash', 'late')
             WHERE tin = '11111111100001'",
            [],
        )
        .unwrap();
        migrate_database(&conn).unwrap();
        let pin: Option<String> = conn
            .query_row(
                "SELECT pin_hash FROM taxpayers WHERE tin_root = '111111111'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pin.as_deref(), Some("head-pin"));
        let late: Option<String> = conn
            .query_row(
                "SELECT json_extract(data_json, '$.profile_pin_hash') FROM profiles
                 WHERE tin = '11111111100001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(late, None);
    }

    #[test]
    fn test_v22_infers_helpdesk_from_admin_credentials() {
        let conn = v19_conn();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![
                "11111111100000",
                v19_profile_json("Owner", "11111111100000")
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app_totp_secret', 'ADMINSECRET')",
            [],
        )
        .unwrap();
        migrate_database(&conn).unwrap();
        assert_eq!(setting(&conn, "access_mode").as_deref(), Some("helpdesk"));
        assert_eq!(setting(&conn, "admin_tin_root"), None);
    }

    #[test]
    fn test_v22_infers_solo_with_the_earliest_taxpayer_as_owner() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch(
            "ALTER TABLE taxpayers DROP COLUMN pin_hash;
             ALTER TABLE taxpayers DROP COLUMN totp_secret;
             PRAGMA user_version = 21;",
        )
        .unwrap();
        for (tin, created_at) in [
            ("33333333300000", "2024-05-01 00:00:00"),
            ("22222222200000", "2023-01-01 00:00:00"),
            ("11111111100000", "2023-01-01 00:00:00"),
        ] {
            conn.execute(
                "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                rusqlite::params![tin, v19_profile_json("Owner", tin)],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO taxpayers (tin_root, name, taxpayer_type, created_at)
                 VALUES (?1, 'Owner', 'Individual', ?2)",
                rusqlite::params![&tin[..9], created_at],
            )
            .unwrap();
        }
        migrate_database(&conn).unwrap();
        assert_eq!(setting(&conn, "access_mode").as_deref(), Some("solo"));
        assert_eq!(
            setting(&conn, "admin_tin_root").as_deref(),
            Some("111111111"),
            "created_at first, then TIN root"
        );
    }

    #[test]
    fn test_v22_leaves_a_fresh_install_unset() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        assert_eq!(setting(&conn, "access_mode"), None);
        assert_eq!(setting(&conn, "admin_tin_root"), None);
    }

    #[test]
    fn test_v22_keeps_an_access_mode_already_chosen() {
        let conn = v19_conn();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![
                "11111111100000",
                v19_profile_json("Owner", "11111111100000")
            ],
        )
        .unwrap();
        conn.execute_batch("INSERT INTO settings (key, value) VALUES ('access_mode', 'helpdesk');")
            .unwrap();
        migrate_database(&conn).unwrap();
        assert_eq!(setting(&conn, "access_mode").as_deref(), Some("helpdesk"));
        assert_eq!(setting(&conn, "admin_tin_root"), None);
    }

    #[test]
    fn test_v20_groups_profiles_by_tin_root_without_touching_them() {
        use crate::tax_profile::{BranchName, GroupingReview};

        let conn = v19_conn();
        let profiles = [
            // Single branch.
            ("Solo Trader", "11111111100000"),
            // Two branches, same name; legacy 3-digit head-office code.
            ("Same Name Corp", "222222222000"),
            ("same  name corp", "22222222200001"),
            // Different names under one root.
            ("Juan Dela Cruz", "33333333300000"),
            ("Juan Dela Cruz Bakery", "33333333300002"),
            // No head office.
            ("Branch Only", "44444444400003"),
        ];
        for (name, tin) in profiles {
            conn.execute(
                "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                rusqlite::params![tin, v19_profile_json(name, tin)],
            )
            .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, period_key, status, data_json)
             VALUES ('11111111100000', '2551Q', 2025, 4, 'Q4', 'Confirmed', '{\"submitted_at\":\"2026-05-10T01:02:03+00:00\"}');
             INSERT INTO per_year_forms (tin, taxable_year, form_code, frequency, source)
             VALUES ('33333333300002', 2026, '2551Q', 'quarterly', 'reviewed_cor');",
        )
        .unwrap();
        let protected = [
            "SELECT id, tin, data_json FROM profiles ORDER BY id",
            "SELECT * FROM form_drafts ORDER BY id",
            "SELECT * FROM per_year_forms ORDER BY id",
        ];
        let before: Vec<_> = protected.iter().map(|sql| all_rows(&conn, sql)).collect();

        migrate_database(&conn).unwrap();

        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);
        let after: Vec<_> = protected.iter().map(|sql| all_rows(&conn, sql)).collect();
        assert_eq!(before, after, "v20 must not rewrite profiles or returns");

        let db = crate::db::Database {
            conn,
            _owner_lock: None,
            reader_key: None,
        };
        let taxpayers = db.list_taxpayers().unwrap();
        let summary: Vec<_> = taxpayers
            .iter()
            .map(|entry| {
                (
                    entry.taxpayer.tin_root.as_str(),
                    entry.taxpayer.name.as_str(),
                    entry
                        .branches
                        .iter()
                        .map(|branch| (branch.tin.as_str(), branch.is_head_office))
                        .collect::<Vec<_>>(),
                    entry.taxpayer.grouping_review.clone(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    "444444444",
                    "Branch Only",
                    vec![("44444444400003", false)],
                    Some(GroupingReview {
                        missing_head_office: true,
                        ..GroupingReview::default()
                    }),
                ),
                (
                    "333333333",
                    "Juan Dela Cruz",
                    vec![("33333333300000", true), ("33333333300002", false)],
                    Some(GroupingReview {
                        differing_names: vec![
                            BranchName {
                                tin: "33333333300000".into(),
                                name: "Juan Dela Cruz".into(),
                            },
                            BranchName {
                                tin: "33333333300002".into(),
                                name: "Juan Dela Cruz Bakery".into(),
                            },
                        ],
                        ..GroupingReview::default()
                    }),
                ),
                (
                    "222222222",
                    "Same Name Corp",
                    vec![("222222222000", true), ("22222222200001", false)],
                    None,
                ),
                (
                    "111111111",
                    "Solo Trader",
                    vec![("11111111100000", true)],
                    None
                ),
            ]
        );
        assert_eq!(
            db.list_taxpayers().unwrap()[2].branches[0].branch_code,
            "00000"
        );

        // Old JSON, COR versions included, still loads through the normal API.
        let loaded = db.list_profiles().unwrap();
        assert_eq!(loaded.len(), profiles.len());
        assert!(loaded.iter().all(|profile| {
            profile.profile_versions[0].source == crate::profile::TaxProfileVersionSource::ManualCor
        }));

        // Idempotent: another startup changes nothing.
        let taxpayers_before = all_rows(&db.conn, "SELECT * FROM taxpayers ORDER BY tin_root");
        migrate_database(&db.conn).unwrap();
        assert_eq!(
            taxpayers_before,
            all_rows(&db.conn, "SELECT * FROM taxpayers ORDER BY tin_root")
        );
        assert_eq!(
            after,
            protected
                .iter()
                .map(|sql| all_rows(&db.conn, sql))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_startup_repair_groups_profiles_added_after_v20_and_drops_orphans() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        // An older build (no grouping hook) adds a profile after v20 ran, and
        // its last profile under another root disappears.
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![
                "55555555500000",
                v19_profile_json("Late Arrival", "55555555500000")
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO taxpayers (tin_root, name, taxpayer_type) VALUES ('666666666', 'Gone', 'Individual')",
            [],
        )
        .unwrap();

        migrate_database(&conn).unwrap();

        let rows = all_rows(
            &conn,
            "SELECT tin_root, name FROM taxpayers ORDER BY tin_root",
        );
        assert_eq!(
            rows,
            vec![vec![Some("555555555".into()), Some("Late Arrival".into())]]
        );
    }

    /// v23 on a v22 database: every branch's years get a record, from the
    /// one confirmed version covering the year, else from the flat fields;
    /// the head office's records cover every year of the taxpayer and take
    /// the year's flat election (its own, else a branch's); a branch's own
    /// record holds only the facts it owns; profile JSON is untouched.
    #[test]
    fn test_v23_backfills_year_facts_on_a_v22_database() {
        use crate::profile::{
            EoptTier, IncomeTaxElection, TaxClassification, TaxProfileVersion,
            TaxProfileVersionSource, TaxProfileVersionStatus, TaxpayerProfile,
        };
        use crate::tax_profile::YearFacts;

        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch("DROP TABLE year_facts; PRAGMA user_version = 22;")
            .unwrap();

        let profile_json = |tin: &str, extra: serde_json::Value| {
            let mut value = serde_json::json!({
                "id": null,
                "full_name": "Juana Santos",
                "tin": {"segment1": &tin[0..3], "segment2": &tin[3..6], "segment3": &tin[6..9], "branch": &tin[9..]},
                "rdo_code": "039",
                "line_of_business": "Flat line",
                "registered_address": "Quezon City",
                "zip_code": "1100",
                "phone": "",
                "email": "",
                "default_form_type": "",
                "taxpayer_type": "Individual",
                "tax_classification": "SelfEmployed",
                "eopt_tier": "Small",
                "business_start_date": "2018-01-01",
                "atc_codes": ["PT010"]
            });
            for (key, item) in extra.as_object().unwrap() {
                value[key] = item.clone();
            }
            let mut profile: TaxpayerProfile = serde_json::from_value(value).unwrap();
            if tin.ends_with("00000") {
                let mut version = TaxProfileVersion::from_profile_backfill(&profile);
                version.id = "cor-2024".into();
                version.source = TaxProfileVersionSource::ManualCor;
                version.status = TaxProfileVersionStatus::Confirmed;
                version.effective_from = chrono::NaiveDate::from_ymd_opt(2024, 1, 1);
                version.effective_until = chrono::NaiveDate::from_ymd_opt(2024, 12, 31);
                version.needs_effective_date_review = false;
                version.tax_classification = Some(TaxClassification::MixedIncome);
                version.eopt_tier = Some(EoptTier::Medium);
                version.cor.registration_date = version.effective_from;
                version.cor.line_of_business_description = "COR line".into();
                profile.profile_versions = vec![version];
            }
            serde_json::to_string(&profile).unwrap()
        };
        let head = "22233344400000";
        let branch = "22233344400001";
        let head_json = profile_json(head, serde_json::json!({}));
        let branch_json = profile_json(
            branch,
            serde_json::json!({
                "line_of_business": "Branch line",
                "tax_elections": [{
                    "taxable_year": 2025, "election": "EightPercent",
                    "elected_at": "2025-03-01T00:00:00", "source_form": "2551Qv2018"
                }]
            }),
        );
        conn.execute(
            "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
            rusqlite::params![head, head_json, r#"{"tax_years":[2023,2024]}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
            rusqlite::params![branch, branch_json, r#"{"tax_years":[2026]}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO per_year_forms (tin, taxable_year, form_code, frequency, active, source, custom)
             VALUES (?1, 2025, '2551Q', 'quarterly', 1, 'manual', 0)",
            [head],
        )
        .unwrap();

        migrate_database(&conn).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);

        let record = |tin: &str, year: i64| -> Option<YearFacts> {
            conn.query_row(
                "SELECT facts_json FROM year_facts WHERE tin = ?1 AND taxable_year = ?2",
                rusqlite::params![tin, year],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .unwrap()
            .map(|json| serde_json::from_str(&json).unwrap())
        };
        let years = |tin: &str| -> Vec<i64> {
            let mut stmt = conn
                .prepare("SELECT taxable_year FROM year_facts WHERE tin = ?1 ORDER BY taxable_year")
                .unwrap();
            stmt.query_map([tin], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        // The head office: its own years, its forms-list year, and the
        // branch's years.
        assert_eq!(years(head), vec![2023, 2024, 2025, 2026]);
        let flat_year = record(head, 2023).unwrap();
        assert_eq!(
            flat_year.tax_classification,
            Some(TaxClassification::SelfEmployed)
        );
        assert_eq!(flat_year.eopt_tier, Some(EoptTier::Small));
        assert_eq!(flat_year.line_of_business.as_deref(), Some("Flat line"));
        assert_eq!(
            flat_year.business_start_date,
            chrono::NaiveDate::from_ymd_opt(2018, 1, 1)
        );
        assert_eq!(flat_year.atc_codes, vec!["PT010".to_string()]);
        assert_eq!(flat_year.income_tax_election, None);
        // The one confirmed version covering 2024 fills that year.
        let cor_year = record(head, 2024).unwrap();
        assert_eq!(
            cor_year.tax_classification,
            Some(TaxClassification::MixedIncome)
        );
        assert_eq!(cor_year.eopt_tier, Some(EoptTier::Medium));
        assert_eq!(cor_year.line_of_business.as_deref(), Some("COR line"));
        assert_eq!(
            cor_year.business_start_date,
            chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
        );
        // Only the branch had a 2025 election: it is the head office's.
        let election_year = record(head, 2025).unwrap();
        assert_eq!(
            election_year.income_tax_election,
            Some(IncomeTaxElection::EightPercent)
        );
        assert_eq!(election_year.election_source.as_deref(), Some("2551Q"));
        // The branch: its own years, its own facts only.
        assert_eq!(years(branch), vec![2026]);
        let branch_year = record(branch, 2026).unwrap();
        assert_eq!(branch_year.line_of_business.as_deref(), Some("Branch line"));
        assert_eq!(branch_year.tax_classification, None);
        assert_eq!(branch_year.eopt_tier, None);
        assert_eq!(branch_year.income_tax_election, None);
        // The stored profiles are byte for byte what they were.
        let stored = |tin: &str| -> String {
            conn.query_row(
                "SELECT data_json FROM profiles WHERE tin = ?1",
                [tin],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(stored(head), head_json);
        assert_eq!(stored(branch), branch_json);

        // Startup again: nothing is refilled or changed.
        conn.execute(
            "DELETE FROM year_facts WHERE tin = ?1 AND taxable_year = 2023",
            [head],
        )
        .unwrap();
        migrate_database(&conn).unwrap();
        assert_eq!(years(head), vec![2024, 2025, 2026]);
    }

    /// v24 on a v23 database: the `setups` table appears, empty, and the
    /// year facts already stored stay as they were.
    #[test]
    fn test_v24_adds_the_setups_table_on_a_v23_database() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch(
            "DROP TABLE setups;
             INSERT INTO year_facts (tin, taxable_year, facts_json) VALUES ('00012345300000', 2026, '{}');
             PRAGMA user_version = 23;",
        )
        .unwrap();
        migrate_database(&conn).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);
        let setups: i64 = conn
            .query_row("SELECT count(*) FROM setups", [], |r| r.get(0))
            .unwrap();
        assert_eq!(setups, 0);
        conn.execute(
            "INSERT INTO setups (name, body_json) VALUES ('Mine', '{}')",
            [],
        )
        .unwrap();
        let created: String = conn
            .query_row("SELECT created_at FROM setups", [], |r| r.get(0))
            .unwrap();
        assert!(!created.is_empty());
        let facts: i64 = conn
            .query_row("SELECT count(*) FROM year_facts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(facts, 1, "v23's records are kept");
    }

    /// v27 is the downgrade boundary for restore-held sends: the fact lives in row data an
    /// older build would ignore, so the database itself must be newer than every pre-hold build.
    #[test]
    fn test_v27_marks_the_restore_hold_schema_boundary() {
        assert_eq!(CURRENT_MIGRATION_VERSION, 32);
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.execute_batch("PRAGMA user_version = 25;").unwrap();
        migrate_database(&conn).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_MIGRATION_VERSION);
        let introduced: i64 = conn
            .query_row(
                "SELECT introduced_version FROM schema_feature_gates WHERE feature = 'restore_held_sends'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(introduced, 27);
    }

    /// A pre-v25 verified mailbox cannot be carried forward without the password because
    /// the old marker was password-derived. Tracking is not switched off or archived away:
    /// the stale marker is removed and the profile gets one clear re-verification notice.
    #[test]
    fn test_v25_keeps_tracking_on_and_notifies_for_a_pre_v25_verified_mailbox() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        let profile = serde_json::json!({
            "email": "filer@example.com",
            "email_auth_method": "AppPassword",
            "email_tracking_enabled": true,
            "imap_app_password": "fixture-password",
            "imap_host": "imap.example.test",
            "imap_port": 993,
            "imap_app_password_verified_key": "old-password-derived-marker",
            "imap_app_password_verified_at": "2026-01-02T00:00:00Z"
        });
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES ('00000000000000', ?1)",
            rusqlite::params![serde_json::to_string(&profile).unwrap()],
        )
        .unwrap();
        conn.execute_batch("PRAGMA user_version = 24;").unwrap();
        migrate_database(&conn).unwrap();
        let json: String = conn
            .query_row(
                "SELECT data_json FROM profiles WHERE tin = '00000000000000'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let migrated: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(migrated["email_tracking_enabled"], true);
        for key in [
            "imap_app_password_verified_key",
            "imap_app_password_verified_at",
            "imap_app_password_credential_id",
        ] {
            assert!(migrated.get(key).is_none(), "migration left {key}");
        }
        let notice: String = conn
            .query_row(
                "SELECT title FROM app_alerts WHERE tin = '00000000000000' AND kind = 'mailbox_verification_migration_required'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(notice, "Verify your mailbox again");
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM receipt_mail_messages", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0);
    }
    fn v25_shaped_receipts_table(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE submission_receipts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                filename TEXT UNIQUE NOT NULL,
                tin TEXT NOT NULL,
                form_type TEXT NOT NULL,
                period TEXT NOT NULL,
                received_date TEXT NOT NULL,
                received_time TEXT NOT NULL,
                source_from TEXT,
                raw_text TEXT NOT NULL,
                raw_html TEXT,
                email_received_at TEXT,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );",
        )
        .unwrap();
    }

    /// #860 box 3: the rebuild carries every row — two mails sharing one filename included —
    /// with its content key, its id, and nothing overwritten.
    #[test]
    fn v26_carries_every_receipt_row_with_its_content_key() {
        let conn = test_conn();
        conn.execute_batch("DROP TABLE IF EXISTS submission_receipts")
            .unwrap();
        v25_shaped_receipts_table(&conn);
        // A v25-shaped table holds at most one row per filename; rows with distinct
        // filenames stand in for the carried set, keyed by their own content.
        conn.execute(
            "INSERT INTO submission_receipts (id,filename,tin,form_type,period,received_date,received_time,raw_text)
             VALUES (1,'first.xml','00000000000000','1601C','092026','2026-10-01','10:00:00','original')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO submission_receipts (id,filename,tin,form_type,period,received_date,received_time,raw_text)
             VALUES (2,'second.xml','00000000000000','1601C','092026','2026-10-20','10:00:00','amendment')",
            [],
        )
        .unwrap();
        migrate_v26_receipt_rows_one_per_mail(&conn).unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM submission_receipts", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 2, "both receipt mails survive the rebuild");
        let keyed: i64 = conn
            .query_row(
                "SELECT count(*) FROM submission_receipts WHERE content_key IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(keyed, 2);
        let ids: Vec<i64> = {
            let mut stmt = conn
                .prepare("SELECT id FROM submission_receipts ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(ids, vec![1, 2], "ids are carried, nothing rewritten");
        // #860 box 5: a carried row's key is exactly what the save path computes for the
        // same confirmation, so mail already stored is never stored a second time after
        // the upgrade — the content-key dedup catches it before any insert.
        let carried_key: String = conn
            .query_row(
                "SELECT content_key FROM submission_receipts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            carried_key,
            crate::db::receipts::receipt_content_key(
                "first.xml",
                "2026-10-01",
                "10:00:00",
                "original",
                None
            ),
            "the carried key is the save path's own key"
        );
        // and the unique index stands guard now
        let dupe = conn.execute(
            "INSERT INTO submission_receipts (filename,tin,form_type,period,received_date,received_time,raw_text,content_key)
             SELECT filename,tin,form_type,period,received_date,received_time,raw_text,content_key FROM submission_receipts WHERE id = 1",
            [],
        );
        assert!(dupe.is_err(), "the content key is unique");
    }

    /// #860 box 3: a kill in the middle of the copy leaves the old table whole and no
    /// `_v26` debris behind; the next open heals and finishes.
    #[test]
    fn v26_a_kill_mid_copy_leaves_the_old_table_whole() {
        struct CutReset;
        impl Drop for CutReset {
            fn drop(&mut self) {
                V26_COPY_CUT_FOR_TEST.with(|cell| cell.set(0));
            }
        }
        let _reset = CutReset;
        let conn = test_conn();
        conn.execute_batch("DROP TABLE IF EXISTS submission_receipts")
            .unwrap();
        v25_shaped_receipts_table(&conn);
        for id in 1..=3 {
            conn.execute(
                "INSERT INTO submission_receipts (id,filename,tin,form_type,period,received_date,received_time,raw_text)
                 VALUES (?1, ?1 || '.xml','00000000000000','1601C','092026','2026-10-01','10:00:00','receipt')",
                [id],
            )
            .unwrap();
        }
        V26_COPY_CUT_FOR_TEST.with(|cell| cell.set(1));
        let err = migrate_v26_receipt_rows_one_per_mail(&conn);
        assert!(err.is_err(), "the injected kill fires");
        // old table whole: all three rows, no content_key column, no debris
        let count: i64 = conn
            .query_row("SELECT count(*) FROM submission_receipts", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 3, "the old table is intact after the kill");
        let debris: bool = conn
            .query_row(
                "SELECT count(*) > 0 FROM sqlite_master WHERE type='table' AND name='submission_receipts_v26'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!debris, "no half-rebuilt table is left behind");
        let has_key_column: bool = conn
            .prepare("PRAGMA table_info(submission_receipts)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .any(|column| column.unwrap() == "content_key");
        assert!(!has_key_column, "the old shape is untouched");
        // the heal: cut cleared, the next migration run finishes the rebuild
        V26_COPY_CUT_FOR_TEST.with(|cell| cell.set(0));
        migrate_v26_receipt_rows_one_per_mail(&conn).unwrap();
        let keyed: i64 = conn
            .query_row(
                "SELECT count(*) FROM submission_receipts WHERE content_key IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(keyed, 3, "the heal carries every row");
    }

    /// #860 box 3: an older build opening a newer database refuses clearly instead of
    /// failing silently.
    #[test]
    fn a_newer_database_is_a_clear_refusal_at_open() {
        let conn = test_conn();
        migrate_database(&conn).unwrap();
        conn.pragma_update(None, "user_version", CURRENT_MIGRATION_VERSION + 1)
            .unwrap();
        let err = migrate_database(&conn).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("newer version of Buwiz Forms"),
            "the refusal is clear: {text}"
        );
        // and a database AT this version still opens fine
        conn.pragma_update(None, "user_version", CURRENT_MIGRATION_VERSION)
            .unwrap();
        migrate_database(&conn).unwrap();
    }

    /// #860 review: a database at ANY older version the app can meet opens through the v26
    /// step with every receipt row carried. The receipts table is shaped as an older build
    /// left it — crucially without `email_received_at`, which only the in-loop v17 hook or
    /// the post-loop heal adds, so versions 18 to 25 reach the v26 copy without it.
    #[test]
    fn v26_opens_every_older_version_and_carries_every_receipt_row() {
        for old_version in 17..=25 {
            let conn = test_conn();
            migrate_database(&conn).unwrap();
            conn.execute_batch("DROP TABLE IF EXISTS submission_receipts")
                .unwrap();
            // the pre-#848 shape: no content_key, no email_received_at
            conn.execute_batch(
                "CREATE TABLE submission_receipts (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    filename TEXT NOT NULL UNIQUE,
                    tin TEXT NOT NULL,
                    form_type TEXT NOT NULL,
                    period TEXT NOT NULL,
                    received_date TEXT NOT NULL,
                    received_time TEXT NOT NULL,
                    source_from TEXT,
                    raw_text TEXT NOT NULL,
                    raw_html TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now'))
                )",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO submission_receipts (id,filename,tin,form_type,period,received_date,received_time,raw_text,raw_html)
                 VALUES (1,'a.xml','00000000000000','1601C','092026','2026-10-01','10:00:00','first text','<p>first</p>')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO submission_receipts (id,filename,tin,form_type,period,received_date,received_time,raw_text)
                 VALUES (2,'b.xml','00000000000000','1601C','092026','2026-10-02','10:00:00','second text')",
                [],
            )
            .unwrap();
            conn.pragma_update(None, "user_version", old_version)
                .unwrap();
            migrate_database(&conn)
                .unwrap_or_else(|err| panic!("a database at version {old_version} opens: {err}"));
            let rows: i64 = conn
                .query_row("SELECT count(*) FROM submission_receipts", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(rows, 2, "version {old_version}: every row carried");
            let keyed: i64 = conn
                .query_row(
                    "SELECT count(*) FROM submission_receipts WHERE content_key IS NOT NULL",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(keyed, 2, "version {old_version}: every row keyed");
            let text: String = conn
                .query_row(
                    "SELECT raw_text FROM submission_receipts WHERE id = 1",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                text, "first text",
                "version {old_version}: row content intact"
            );
        }
    }
    /// #524 box 7: the database the released public v0.2.0 app wrote (committed at
    /// `docs/proof/524/v0.2.0-release-produced.db`, invented fixture data only) opens the way the
    /// app opens an older database: the schema migrations carry it from v0.2.0's version 24 to
    /// today's version and its rows survive — the one taxpayer, the one draft and the six
    /// settings readable through the app's own read calls. The test works on a copy: the
    /// committed file is never opened for writing.
    #[test]
    fn the_released_v020_database_migrates_to_today_with_its_rows_readable() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/proof/524/v0.2.0-release-produced.db");
        let committed_bytes = std::fs::read(&source).unwrap();

        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("bir_data.db");
        std::fs::write(&copy, &committed_bytes).unwrap();
        let before: i64 = rusqlite::Connection::open(&copy)
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(before, 24, "the committed file is v0.2.0's schema");

        let db = crate::db::Database::open(&copy).unwrap();
        let version: i64 = rusqlite::Connection::open(&copy)
            .unwrap()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            version,
            super::CURRENT_MIGRATION_VERSION as i64,
            "the migrations finish at today's version"
        );

        let profile = db
            .get_profile("12345678800000")
            .unwrap()
            .expect("the v0.2.0 taxpayer is readable after the migration");
        assert_eq!(profile.full_name, "Owner Trading");

        let drafts = db.list_draft_summaries("12345678800000", 2026).unwrap();
        assert_eq!(drafts.len(), 1, "the one v0.2.0 draft survives");
        assert_eq!(drafts[0].form_code, "0619E");

        for key in [
            "deadline_overrides",
            "official_holidays_seeded",
            "google_calendar_sync_requested",
            "admin_tin_root",
            "access_mode",
            "admin_recovery_key_hash",
        ] {
            assert!(
                db.get_setting(key).unwrap().is_some(),
                "setting {key} is readable after the migration"
            );
        }
        assert_eq!(
            db.get_setting("access_mode").unwrap().as_deref(),
            Some("solo")
        );

        drop(db);
        assert_eq!(
            std::fs::read(&source).unwrap(),
            committed_bytes,
            "the committed fixture file is untouched"
        );
    }
}
