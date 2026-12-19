//! The legacy claim: the one `bir_data.db` of an install from before rooms becomes the room of the account that may
//! open it (accounts-and-lock PLAN §A.3).
//!
//! **No call site in the app** (O2). Only this module's tests and the rehearsal harness call it; A3a adds the launch
//! resume and the sign-in call, A3a-2 the legacy unlock page. Until then nothing here runs in a build that ships.
//!
//! What it guarantees, step by step (PLAN §A.3.2):
//! 1. **Start.** Signed in, not practice, not single-room mode, the legacy file there, its owner lock held through the
//!    process holder ([`crate::db::hold_owner_lock`], X1) from here to the end of the move.
//! 2. **The probe and the unlock** ([`probe_legacy`], [`LockedClaim::unlock`]), on a scratch copy under the device
//!    folder: the legacy file is not opened in place, so "Not mine" leaves it exactly as it was. The record names a
//!    room only once the credential passed, and for the account signed in now (N3).
//! 3. **The raw safety copy** (M2): a bare connection with no create and no migrations checkpoints the file and reads
//!    its `user_version`; the bytes become the single `bir_data.db` of `backups/bir_data.pre-rooms-<stamp>-<sha16>.zip`,
//!    written as `.partial`, fsynced, renamed without replacing, and read back. One zip per raw file.
//! 4. **The move**: the zip re-checked (M1), the room folder made, then SQLite's online backup copies the
//!    legacy database into the room file in place. Backup completion, `integrity_check`, the schema and every
//!    table's row count are the proof; only after that proof is the legacy file renamed aside, never deleted.
//!    The safety files beside the legacy file move along.
//! 5. **The room row** in `device.db`.
//! 6. **Fixups** in the room file (this build's open, `buwiz_server_url` gone, `hand_to_clients`) and in `device.db`
//!    (the device keys, `owner_lock`).
//! 7. **The run-time checks** (ruling 2): the room file still matches the logical copy proof before step 6, and
//!    the room opens with `quick_check` ok after it. A failure after the move is "moved, not opened": no empty
//!    room, the zip kept.
//! 8. **Done.**
//!
//! Resume is decided from the files, never from the record ([`LegacyClaim::start`], PLAN §A.3.3); the record in
//! `device.db`'s `migration` table is for support and the log. Every file is opened with no create: a missing file
//! is an answer ("moved" or "nothing to claim"), never a new empty file.

mod files;
#[cfg(test)]
pub(crate) mod fixtures;
mod probe;
#[cfg(test)]
mod rehearsal;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::{Database, OwnerLock};
/// Lowercase hex SHA-256 of a file, as the pre-rooms backup record stores it.
pub fn file_sha256(path: &std::path::Path) -> std::io::Result<String> {
    files::sha256_file(path)
}

/// Lowercase hex SHA-256 of the one `bir_data.db` inside a pre-rooms safety zip.
pub fn zip_entry_sha256(path: &std::path::Path) -> std::io::Result<String> {
    files::zip_entry_sha256(path)
}

use crate::rooms::{
    DeviceStore, DeviceStoreError, DeviceStoreRef, Layout, RoomId, RoomLookup, RoomRecord,
};

pub use probe::{CredentialKinds, LegacyProbe, probe_legacy};

/// The `migration` row of the claim's record (PLAN §A.3.2).
pub const RECORD_KEY: &str = "legacy";
/// The `migration` row listing the rooms whose account said "Not mine" (a JSON array of room ids).
pub const NOT_MINE_KEY: &str = "legacy.not_mine";
/// The `migration` row naming the offered file consumed into a room (B2/B2b). The value keys the
/// consumption by room and content hash, never by inode: a copy or a reappeared inode of the same
/// bytes is the same offer. `importing` resumes; `imported` skips only the import itself.
pub const OFFER_CONSUMED_KEY: &str = "legacy.offer_consumed";

/// Whether the offered file's import has not yet been witnessed as committed or has been.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OfferConsumptionState {
    Importing,
    Imported,
}

/// The offer-consumption mark. The hash is of the exact scratch copy exported; the room is the one
/// account room the import belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OfferConsumption {
    pub room: String,
    pub sha256: String,
    pub state: OfferConsumptionState,
}

/// How the file now at the legacy path matches the consumption mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OfferConsumptionMatch {
    None,
    Own(OfferConsumptionState),
    OtherRoom,
}
/// The `migration` row that says "Use this computer's login" was used once for the claim (PLAN §A.3.1). Once per
/// claim, never once forever: the row is deleted whenever the claim ends — at Done, at Closed, in
/// [`LegacyClaim::clear_permanent`], and on any transient or permanent failure before the move (a pre-move resume
/// needs a new unlock, so that counts as the claim ending: the person is never left without their fallback).
pub const OS_LOGIN_USED_KEY: &str = "legacy.os_login_used";

/// The device folders whose claim ran `start()` in this session (R1). A room's database is never opened before
/// its folder is in here: the open runs migrations and a checkpoint, and those writes change the bytes the
/// move's hash check still needs as evidence — the move would close unfinished.
static STARTED_THIS_SESSION: std::sync::Mutex<std::collections::BTreeSet<std::path::PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// R1(d): the set's key is canonical — a folder reached through a symlinked parent, or a differently cased
/// path on a case-insensitive filesystem, is the same folder, so a person is never refused their own room.
/// Canonicalized on insert and on lookup, the same way, as `ClaimRun::begin` keys its set.
fn started_key(device_dir: &std::path::Path) -> std::path::PathBuf {
    device_dir
        .canonicalize()
        .unwrap_or_else(|_| device_dir.to_path_buf())
}

/// Tests simulate a new session — a kill and relaunch — by forgetting what this session answered.
#[cfg(test)]
pub(crate) fn clear_started_for_test(device_dir: &std::path::Path) {
    let key = started_key(device_dir);
    STARTED_THIS_SESSION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&key);
}

fn started_insert(device_dir: &std::path::Path) {
    STARTED_THIS_SESSION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(started_key(device_dir));
}

/// The evidence half of the room-open rule (G1): the room does not open while the claim's record names
/// it and the step is in [Copied, HashChecked) — a migration or a checkpoint would change the bytes the
/// hash check still needs. The record unreadable is a refusal whenever any rooms exist (failing closed:
/// an unreadable record can hide exactly the move this rule protects). bir-headless serve calls this
/// directly: its process never runs `start()`, so the started half cannot apply to it.
pub fn room_move_evidence_clear(
    layout: &crate::rooms::Layout,
    room_id: &crate::rooms::RoomId,
) -> Result<(), String> {
    let unreadable = || {
        format!(
            "the legacy claim's record cannot be read while rooms exist on this device; the room {} does not open since the record can hide an unfinished move",
            room_id
        )
    };
    let record = match LegacyClaim::at(layout.clone()) {
        Ok(claim) => match claim.record() {
            Ok(record) => record,
            Err(_) if layout.has_rooms() => return Err(unreadable()),
            Err(_) => None,
        },
        Err(_) if layout.has_rooms() => return Err(unreadable()),
        Err(_) => None,
    };
    let pending = record.is_some_and(|record| {
        if !(record.step >= Step::Copied
            && record.step < Step::HashChecked
            && record.room.as_deref() == Some(room_id.as_str()))
        {
            return false;
        }
        // `Copied` is written before the online backup starts so a crash can recognise a
        // completed copy. If the backup itself failed or the process died inside it, the room
        // is still empty or partial and does not match that proof. Then there is no copied
        // room evidence to protect: opening the clean room behind a fresh legacy-unlock retry
        // is exactly how the claim recovers. A proof-matching room stays pending; start() must
        // finish its move evidence first.
        if record.step == Step::Copied
            && let Some(proof) = &record.copy_proof
        {
            return files::logical_copy_matches(&layout.room_database(room_id), proof);
        }
        true
    });
    if pending {
        return Err(
            "the legacy claim's move is unfinished on this device (the record is not yet hash-checked); the room does not open until the claim finishes it"
                .into(),
        );
    }
    Ok(())
}

/// The whole room-open rule (G1): `start()` ran to a definitive answer for the device in this session,
/// and no unchecked move evidence names this room. Every open of a room's database — the slot's real
/// path, the restore's reopen, the legacy choke point — goes through here.
pub fn room_open_allowed(
    layout: &crate::rooms::Layout,
    room_id: &crate::rooms::RoomId,
) -> Result<(), String> {
    if !claim_started_this_session(layout.device_dir()) {
        return Err(
            "the legacy claim's start() has not run for this device folder in this session; a room's database is never opened before it (R1)"
                .into(),
        );
    }
    room_move_evidence_clear(layout, room_id)
}

pub fn claim_started_this_session(device_dir: &std::path::Path) -> bool {
    let key = started_key(device_dir);
    STARTED_THIS_SESSION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains(&key)
}
/// The scratch folder under the device folder: probe copies, swept at every launch.
pub const SCRATCH_DIR: &str = "scratch";
/// What the pre-rooms safety zips are called, before `<stamp>-<sha16>.zip`.
pub const ZIP_PREFIX: &str = "bir_data.pre-rooms-";
/// The device-wide settings keys (PLAN §A.1 point 5) step 6 copies into `device_settings` where it has none.
pub const DEVICE_SETTING_KEYS: [&str; 4] = [
    "theme_preference",
    "global_hotkey_key",
    crate::log_files::RETENTION_SETTING,
    "auto_update_download",
];
/// The setting step 6 deletes from the room file (it is device-wide now).
pub const OBSOLETE_SERVER_URL_SETTING: &str = "buwiz_server_url";
/// The room file's hand-to-clients switch, written from the access mode at step 6 (§C.1).
pub const HAND_TO_CLIENTS_SETTING: &str = "hand_to_clients";
/// The pre-rooms zip is kept at least this long after the claim (PLAN §A.3.8).
pub const ZIP_KEEP_DAYS: i64 = 30;
/// … and until the app was launched on this many distinct days since.
pub const ZIP_KEEP_LAUNCH_DAYS: usize = 5;

/// The build that wrote a failure: a different build retries a permanent failure (a later build may handle it).
const BUILD: &str = env!("CARGO_PKG_VERSION");

// ------------------------------------------------------------------------------------------------ who claims

/// The account signed in now, from the saved sign-in.
#[derive(Clone, PartialEq, Eq)]
pub struct Claimant {
    /// The saved sign-in's `server_url` (normalised here, [`crate::rooms::room_origin`]).
    pub server_url: String,
    pub user_id: String,
    pub email: Option<String>,
    /// The store-review account (`StoredAccount.practice`): it never claims (PLAN §A.3.1).
    pub practice: bool,
}
impl_pii_format!(Claimant, user_id, email);

/// The claimant's room: its id and the identity a `rooms` row is written with.
#[derive(Clone, PartialEq, Eq)]
struct ClaimRoom {
    room_id: RoomId,
    origin: String,
    user_id: String,
    email: Option<String>,
}
impl_pii_format!(ClaimRoom, user_id, email);

/// How the legacy file was opened at the legacy unlock (PLAN §A.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnlockedBy {
    /// The file had no lock.
    NoLock,
    Pin,
    Authenticator,
    RecoveryKey,
    /// "Use this computer's login" (A3a-2's OS check said yes).
    ComputerLogin,
}

/// What the person typed (or did) at the legacy unlock.
pub enum LegacyCredential<'a> {
    /// The 4 digits.
    Pin(&'a str),
    /// The 6-digit code of the admin's authenticator.
    AuthenticatorCode(&'a str),
    /// The recovery key, as typed.
    RecoveryKey(&'a str),
    /// The OS confirmed the computer's owner (LocalAuthentication / Windows Hello, A3a-2). Accepted once per
    /// unlock offer: every use is a fresh OS check, and the used mark is cleared when the claim ends (at Done,
    /// at Closed, in `clear_permanent`, on any failure before the move) and whenever `start()` will offer an
    /// unlock again, so the fallback is never spent forever. `proven` is the host's fresh OS-owner answer; a false
    /// try is counted like any other wrong credential.
    ComputerLogin { proven: bool },
}

// ------------------------------------------------------------------------------------------------ the record

/// Where a claim got to, as recorded. Resume never trusts it (PLAN §A.3.3); it is for support and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// A claim began and no credential has passed yet (the record names no room).
    #[default]
    Started,
    /// Step 2 passed: `room` and `unlocked_by` are written.
    Unlocked,
    /// Step 3 passed: the zip is written and checked.
    Copied,
    /// Step 4 passed: the file is in the room.
    Moved,
    /// Step 5 passed.
    RoomRow,
    /// Step 7's hash check passed (before step 6).
    HashChecked,
    /// Step 6 passed.
    Fixed,
    /// Step 7's open check passed.
    OpenChecked,
    Done,
    /// The legacy file and the room file were both gone: nothing to claim.
    Closed,
}

/// A failure the record keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecordedFailure {
    Transient {
        cause: TransientCause,
        step: Step,
        at: String,
    },
    Permanent {
        reason: PermanentReason,
        detail: String,
        at: String,
        build: String,
    },
    MovedNotOpened {
        reason: MovedNotOpenedReason,
        detail: String,
        at: String,
        build: String,
    },
}

/// The logical content a legacy database must have after SQLite's online backup copies it.
/// The backup's output is not byte-for-byte the source, so equality is the schema, its
/// row counts, typed row content and `user_version`, with the destination's integrity check beside them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyProof {
    pub user_version: i32,
    pub schema_sha256: String,
    pub row_counts: std::collections::BTreeMap<String, u64>,
    /// Every row's typed values, independent of storage order.
    #[serde(default)]
    pub content_sha256: String,
}

impl CopyProof {
    /// Whether this recorded proof describes `actual`. A pre-content-proof record has an empty
    /// content digest and keeps its old schema-plus-count meaning; every proof written now is strict.
    pub(crate) fn matches(&self, actual: &Self) -> bool {
        self.user_version == actual.user_version
            && self.schema_sha256 == actual.schema_sha256
            && self.row_counts == actual.row_counts
            && (self.content_sha256.is_empty() || self.content_sha256 == actual.content_sha256)
    }
}

/// `device.db`'s `migration` row `legacy` (PLAN §A.3.2), written at `synchronous = FULL` after each step.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Record {
    pub stamp: String,
    /// The claimant's room: written with `unlocked_by` at the end of step 2, never before (N3).
    pub room: Option<String>,
    /// The claimant's normalised origin, user id and email, written with `room`, so steps 5–8 of a claim cut after the
    /// move write the claimer's row whoever is signed in when it resumes.
    pub origin: Option<String>,
    pub user_id: Option<String>,
    pub email: Option<String>,
    pub unlocked_by: Option<UnlockedBy>,
    pub os_login_used: bool,
    pub raw_user_version: Option<i32>,
    pub raw_sha256: Option<String>,
    /// The zip's file name in `backups/`.
    pub zip: Option<String>,
    pub zip_sha256: Option<String>,
    /// The logical content copied into the room by SQLite's online backup. Kept before the
    /// copy begins so a crash after the copy or its rename can still recognise the proven room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_proof: Option<CopyProof>,
    /// The name the proven legacy file was renamed aside under, in the device folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_aside_file: Option<String>,
    /// The copy proof was settled at the verify step (online backup), or the
    /// pre-backup byte copy was hash-checked here (compatibility records only).
    pub hash_checked: bool,
    pub open_checked: bool,
    pub step: Step,
    pub failure: Option<RecordedFailure>,
    pub done_at: Option<String>,
    /// The distinct local calendar days the app was launched on since `done_at` (PLAN §A.3.8).
    pub launch_days: Vec<String>,
    /// The room was opened since `done_at`.
    pub room_opened_since: bool,
    pub zip_deleted_at: Option<String>,
    /// The legacy file's identity when it was probed (C1). A link or a rename keeps it, so a room file with this
    /// identity is the legacy file moved; any other room file is not, whatever the record says.
    #[serde(default)]
    pub legacy_file: Option<crate::safe_fs::FileId>,
    /// The PHC string of the PIN typed at the legacy unlock, kept only until step 6 writes it into `owner_lock`, so a
    /// claim cut after the move still gives the owner the PIN they typed. Cleared at done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_pin_phc: Option<PinPhc>,
}
impl_pii_format!(Record, user_id, email);

/// The PHC string of the owner PIN typed at the legacy unlock: stored as it is, never printed (C9).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PinPhc(String);

impl std::fmt::Debug for PinPhc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinPhc(<redacted>)")
    }
}

/// Whether the first owner PIN of `room` still needs a fresh proof because the room came from a locked
/// legacy file whose typed credential did not become the owner PIN. The claim record is the only durable
/// evidence of that state: it is written before the move and kept after Done. No record means no requirement;
/// a present record that cannot be parsed, or any store error while reading it, fails closed as a requirement.
pub fn first_owner_pin_proof_required(store: &DeviceStoreRef, room: &RoomId) -> bool {
    let read = store.with(false, |device| {
        Ok(device
            .conn()
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                params![RECORD_KEY],
                |row| row.get::<_, String>(0),
            )
            .optional()?)
    });
    let raw = match read {
        Ok(Some(raw)) => raw,
        Ok(None) => None,
        Err(error) => {
            tracing::warn!("first owner-PIN proof state unreadable: {error}");
            return true;
        }
    };
    let Some(raw) = raw else {
        return false;
    };
    match serde_json::from_str::<Record>(&raw) {
        Ok(record) => {
            record.room.as_deref() == Some(room.as_str())
                && record.step >= Step::Fixed
                && record.step != Step::Closed
                && matches!(
                    record.unlocked_by,
                    Some(
                        UnlockedBy::Authenticator
                            | UnlockedBy::RecoveryKey
                            | UnlockedBy::ComputerLogin
                    )
                )
        }
        Err(error) => {
            tracing::warn!("first owner-PIN proof record unparsable: {error}");
            true
        }
    }
}

/// Whether the first-PIN proof page may offer the device login for this same file. This is deliberately no
/// broader than the upgrade page's fallback: a locked file, a platform whose upgrade page offered the check,
/// and a claim that did not already use that one device-login proof. A missing or broken record does not offer it.
pub fn first_owner_pin_device_proof_offered(store: &DeviceStoreRef, room: &RoomId) -> bool {
    let read = store.with(false, |device| {
        Ok(device
            .conn()
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                params![RECORD_KEY],
                |row| row.get::<_, String>(0),
            )
            .optional()?)
    });
    let Ok(Some(Some(raw))) = read else {
        return false;
    };
    let Ok(record) = serde_json::from_str::<Record>(&raw) else {
        return false;
    };
    let required = record.room.as_deref() == Some(room.as_str())
        && record.step >= Step::Fixed
        && record.step != Step::Closed
        && matches!(
            record.unlocked_by,
            Some(UnlockedBy::Authenticator | UnlockedBy::RecoveryKey | UnlockedBy::ComputerLogin)
        );
    let os_can_check = cfg!(windows) || cfg!(target_os = "macos") || cfg!(target_os = "ios");
    required && os_can_check && !record.os_login_used
}

impl Record {
    fn room_id(&self) -> Option<RoomId> {
        self.room.as_deref().and_then(RoomId::parse)
    }

    fn claim_room(&self) -> Option<ClaimRoom> {
        Some(ClaimRoom {
            room_id: self.room_id()?,
            origin: self.origin.clone()?,
            user_id: self.user_id.clone()?,
            email: self.email.clone(),
        })
    }

    fn moved(&self) -> bool {
        self.step >= Step::Moved && self.step != Step::Closed
    }
}

// ------------------------------------------------------------------------------------------------ failures

/// A transient failure: nothing moved, or the move is resumable; Try again (PLAN §A.3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransientCause {
    /// The owner lock is held: another copy of the app, an old version running.
    OwnerLockHeld,
    DiskFull,
    Io,
    /// A `-wal` or `-shm` came back after the checkpoint: another program has the file open.
    WalReturned,
    /// The legacy file was replaced since it was probed, or the zip no longer matches: start again.
    FileChanged,
    /// A file is already where the move would put the legacy file, and it is not an empty room.
    RoomFileTaken,
    /// Another claim of this device folder is running in this process (C4).
    ClaimInProgress,
}

/// Why a file can never be claimed by this build (PLAN §A.3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermanentReason {
    /// An encrypted file of the painted era, or not SQLite at all.
    NotPlainSqlite,
    /// `quick_check` did not answer ok.
    Damaged,
    /// A schema newer than this build.
    NewerSchema,
    /// This build's open (its migrations) failed on a copy.
    CannotOpen,
    /// `bir_data.db` is a symbolic link (C8): the claim never moves a link in place of a file.
    Symlink,
}

/// Why a moved file did not open (PLAN §A.3.2 step 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovedNotOpenedReason {
    /// The room file's SHA-256 is not the raw file's.
    HashMismatch,
    /// This build's open (its migrations) failed.
    Open,
    /// The fixups failed.
    Fixups,
    /// `quick_check` did not answer ok.
    QuickCheck,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transient {
    pub cause: TransientCause,
    /// Step 3 passed its check in this claim: only then may a page say a copy is saved (M3, ruling 6).
    pub copy_saved: bool,
    /// The error came from finishing the record's own room path, not from this claimant's pre-move probe.
    pub record_room: bool,
    /// The log's detail, with no row data.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permanent {
    pub reason: PermanentReason,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedNotOpened {
    pub room: RoomId,
    pub reason: MovedNotOpenedReason,
    pub detail: String,
}

/// A failure before the move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Transient(Transient),
    Permanent(Permanent),
}

/// "this app's storage" on phones, else the device folder (PLAN §A.3.4).
pub fn storage_label(layout: &Layout, phone: bool) -> String {
    if phone {
        "this app's storage".to_owned()
    } else {
        layout.device_dir().display().to_string()
    }
}

impl Transient {
    /// The page's words (PLAN §A.3.4 and ruling 6): the copy is named only once step 3 passed its check. `folder` is
    /// [`storage_label`]'s.
    pub fn message(&self, folder: &str) -> String {
        let mut text = String::from("Your tax profiles could not be moved to this account yet. ");
        if self.copy_saved {
            text.push_str(&format!(
                "Nothing was changed: they are still where they were, and a copy is saved in {folder}/backups."
            ));
        } else {
            text.push_str("Nothing was changed: they are still where they were.");
        }
        if self.cause == TransientCause::WalReturned {
            text.push_str(
                " Another program has your tax profiles open (an older Buwiz Forms, a backup or antivirus tool). \
                 Close it and press Try again.",
            );
        }
        text
    }
}

impl Permanent {
    /// The note on Home (PLAN §A.3.4, ruled).
    pub fn message(&self) -> String {
        let reason = match self.reason {
            PermanentReason::NotPlainSqlite => {
                "the file is encrypted by an older version, or is not a database"
            }
            PermanentReason::Damaged => "the file is damaged",
            PermanentReason::NewerSchema => "they were saved by a newer version of Buwiz Forms",
            PermanentReason::CannotOpen => "this version cannot open the file",
            PermanentReason::Symlink => "the file is a link to another place",
        };
        format!(
            "Tax profiles from an earlier version of Buwiz Forms could not be moved ({reason}). They are still on this \
             device, unchanged. Write to support@buwiz.com."
        )
    }
}

impl MovedNotOpened {
    /// The one page this account sees (PLAN §A.3.2 step 7), with Sign out.
    pub fn message(&self, folder: &str) -> String {
        format!(
            "Your tax profiles were moved to this account, but this version could not open them. They are unchanged, \
             and a copy is saved in {folder}/backups. Write to support@buwiz.com."
        )
    }
}

// ------------------------------------------------------------------------------------------------ outcomes

/// How a claim (or its resume) ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Every step ran: the file is the claimer's room, both run-time checks passed.
    Done {
        room: RoomId,
        unlocked_by: UnlockedBy,
        /// Rows the direct move carried into the room. Kept and skipped are zero here:
        /// a first claim moves into an empty or absent room rather than merging over rows.
        restored: u32,
        kept: u32,
        skipped: u32,
    },
    /// The file is in the room and this build could not open it: no empty room, the zip kept, the support page.
    MovedNotOpened(MovedNotOpened),
    /// Try again: no room is opened.
    Transient(Transient),
    /// Never claimable by this build: the file left in place, an empty room, the note on Home.
    Permanent(Permanent),
}

impl From<Failure> for Outcome {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Transient(transient) => Self::Transient(transient),
            Failure::Permanent(permanent) => Self::Permanent(permanent),
        }
    }
}

/// Why the claim does not run for this account here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotHere {
    /// The store-review account: an empty room; the legacy file waits.
    Practice,
    /// Single-room mode (a named database in a debug or test run): that file is the room.
    SingleRoom,
    /// The debug "separate dev database" is chosen: the claim takes only `bir_data.db`, never while it is.
    DevDatabase,
}

/// What [`LegacyClaim::start`] found on disk for the account signed in now.
#[derive(Debug)]
pub enum Start {
    /// No legacy file, and nothing to finish.
    Nothing,
    NotHere(NotHere),
    /// This account said "Not mine": the page is not offered to it again.
    DeclinedHere,
    /// A claim cut after the move was finished from the files (steps 5–8). Its room may be another account's.
    Finished(Outcome),
    /// The legacy file holds a credential: the legacy unlock page (A3a-2), or legacy mode before it (§A.3.7).
    Locked(LockedClaim),
    /// No credential: claim straight away.
    Ready(ReadyClaim),
    /// The record says done (the file reappeared), or this account's room has data: offered, never merged (§A.3.6).
    Offer(OfferStart),
    /// The claim cannot run now (transient) or ever with this build (permanent).
    Failed(Failure),
}

// ------------------------------------------------------------------------------------------------ the claim

/// Where the claim runs: a device folder and its device store.
pub struct LegacyClaim {
    layout: Layout,
    store: DeviceStore,
    mode: Option<NotHere>,
}

/// Whether the record's owner fields name `who`. They are written with the room at unlock; an
/// older or partial record they cannot identify is treated as the claimant's, failing closed.
fn record_is_claimant(record: &Record, who: &Claimant) -> bool {
    let (Some(origin), Some(user_id)) = (&record.origin, &record.user_id) else {
        return true;
    };
    let Ok(who_origin) = crate::rooms::room_origin(&who.server_url) else {
        return true;
    };
    origin == &who_origin && user_id == &who.user_id
}

impl LegacyClaim {
    /// The claim of this process: the device folder of [`Layout::here`], refused in single-room mode and while the dev
    /// database is chosen.
    pub fn here() -> Result<Self, DeviceStoreError> {
        let mode = if crate::db::single_room_database().is_some() {
            Some(NotHere::SingleRoom)
        } else if crate::dev_mode::dev_database_path().is_some() {
            Some(NotHere::DevDatabase)
        } else {
            None
        };
        let mut claim = Self::at(Layout::here())?;
        claim.mode = mode;
        Ok(claim)
    }

    /// The claim under `layout`, as on a normal install (the harness and the tests). `device.db` is opened as
    /// [`DeviceStore::open`] does: a lost one is an error, never made again here.
    pub fn at(layout: Layout) -> Result<Self, DeviceStoreError> {
        let store = DeviceStore::open(&layout)?;
        Ok(Self {
            layout,
            store,
            mode: None,
        })
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn store(&self) -> &DeviceStore {
        &self.store
    }

    /// The claim's record, if one was written.
    pub fn record(&self) -> Result<Option<Record>, DeviceStoreError> {
        let raw = self.migration_value(RECORD_KEY)?;
        Ok(raw.and_then(|raw| match serde_json::from_str(&raw) {
            Ok(record) => Some(record),
            Err(error) => {
                tracing::warn!("legacy claim record unreadable: {error}");
                None
            }
        }))
    }

    fn write_record(&self, record: &Record) -> Result<(), DeviceStoreError> {
        let value = serde_json::to_string(record)
            .map_err(|error| DeviceStoreError::Io(std::io::Error::other(error)))?;
        self.set_migration_value(RECORD_KEY, &value)
    }

    fn delete_record(&self) -> Result<(), DeviceStoreError> {
        self.store
            .conn()
            .execute("DELETE FROM migration WHERE key = ?1", params![RECORD_KEY])?;
        Ok(())
    }

    fn migration_value(&self, key: &str) -> Result<Option<String>, DeviceStoreError> {
        Ok(self
            .store
            .conn()
            .query_row(
                "SELECT value FROM migration WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn set_migration_value(&self, key: &str, value: &str) -> Result<(), DeviceStoreError> {
        self.store.conn().execute(
            "INSERT INTO migration (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// The stored offer-consumption mark. A malformed mark fails closed: it cannot be used to
    /// prove that another account may take the file.
    fn offer_consumption(&self) -> Result<Option<OfferConsumption>, DeviceStoreError> {
        let Some(raw) = self.migration_value(OFFER_CONSUMED_KEY)? else {
            return Ok(None);
        };
        // An old-format or otherwise unknown mark is never a start failure. It protects nothing
        // (the new marks are room plus content hash), but it must not strand the sign-in either.
        Ok(serde_json::from_str(&raw).ok())
    }

    /// How `sha256` at the legacy path relates to the consumption mark for `room_id`.
    pub(crate) fn offer_consumption_match(
        &self,
        room_id: &RoomId,
        sha256: &str,
    ) -> Result<OfferConsumptionMatch, DeviceStoreError> {
        let Some(mark) = self.offer_consumption()? else {
            return Ok(OfferConsumptionMatch::None);
        };
        if mark.sha256 != sha256 {
            return Ok(OfferConsumptionMatch::None);
        }
        if mark.room == room_id.as_str() {
            Ok(OfferConsumptionMatch::Own(mark.state))
        } else {
            Ok(OfferConsumptionMatch::OtherRoom)
        }
    }

    pub(crate) fn write_offer_consumption(
        &self,
        room_id: &RoomId,
        sha256: &str,
        state: OfferConsumptionState,
    ) -> Result<(), DeviceStoreError> {
        let value = serde_json::to_string(&OfferConsumption {
            room: room_id.as_str().to_owned(),
            sha256: sha256.to_owned(),
            state,
        })
        .map_err(|error| DeviceStoreError::Io(std::io::Error::other(error)))?;
        self.set_migration_value(OFFER_CONSUMED_KEY, &value)
    }

    fn not_mine_rooms(&self) -> Result<Vec<String>, DeviceStoreError> {
        Ok(self
            .migration_value(NOT_MINE_KEY)?
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default())
    }

    /// "Use this computer's login" was used once for this claim: the button is not shown again (PLAN §A.3.1).
    pub fn os_login_used(&self) -> Result<bool, DeviceStoreError> {
        Ok(self.migration_value(OS_LOGIN_USED_KEY)?.is_some())
    }

    /// Whether the computer login is offered right now: the inverse of the standing mark, as the
    /// locked page reads it. Once per unlock offer; every use is a fresh OS check (L1).
    #[cfg(test)]
    pub(crate) fn offers_computer_login_standing(&self) -> bool {
        !self.os_login_used().unwrap_or(true)
    }

    /// "Use this computer's login" is usable once per unlock offer, never once forever (PLAN §A.3.1): every use
    /// is a fresh OS check, and the used mark goes whenever the claim it was spent in ends — at Done, at Closed,
    /// in [`LegacyClaim::clear_permanent`], on any transient or permanent failure before the move — and whenever
    /// `start()` will offer an unlock (the record is not moved()), so a kill at the wrong second never strands
    /// the fallback.
    fn clear_os_login_used(&self) {
        if let Err(error) = self.store.conn().execute(
            "DELETE FROM migration WHERE key = ?1",
            params![OS_LOGIN_USED_KEY],
        ) {
            tracing::warn!("legacy claim: the computer-login-used mark was not cleared: {error}");
        }
    }

    /// Let an account that said "Not mine" be offered the page again (its own choice, from Settings). Takes the
    /// claim guard ([`ClaimRun::begin`]): the `migration` rows are never written under a running claim.
    pub fn forget_not_mine(&self, who: &Claimant) -> Result<(), DeviceStoreError> {
        let Some(_run) = ClaimRun::begin(&self.layout) else {
            return Err(DeviceStoreError::Io(std::io::Error::other(
                "another claim of this device folder is running in this process",
            )));
        };
        let room = self.claim_room(who).map_err(|error| match error {
            Failure::Transient(transient) => {
                DeviceStoreError::Io(std::io::Error::other(transient.detail))
            }
            Failure::Permanent(permanent) => {
                DeviceStoreError::Io(std::io::Error::other(permanent.detail))
            }
        })?;
        let mut rooms = self.not_mine_rooms()?;
        rooms.retain(|id| id != room.room_id.as_str());
        self.set_migration_value(
            NOT_MINE_KEY,
            &serde_json::to_string(&rooms).unwrap_or_default(),
        )
    }

    /// Allow a permanent failure to be tried again (support, or a later build with a fix): the record keeps the rest.
    /// The retry is a new claim, so the computer-login-used mark goes with the old one. Takes the claim guard
    /// ([`ClaimRun::begin`]): the record is never written under a running claim.
    pub fn clear_permanent(&self) -> Result<(), DeviceStoreError> {
        let Some(_run) = ClaimRun::begin(&self.layout) else {
            return Err(DeviceStoreError::Io(std::io::Error::other(
                "another claim of this device folder is running in this process",
            )));
        };
        if let Some(mut record) = self.record()?
            && matches!(record.failure, Some(RecordedFailure::Permanent { .. }))
        {
            record.failure = None;
            self.write_record(&record)?;
            self.clear_os_login_used();
        }
        Ok(())
    }

    fn claim_room(&self, who: &Claimant) -> Result<ClaimRoom, Failure> {
        let lookup = crate::rooms::room_for(Some(&self.store), &who.server_url, &who.user_id)
            .map_err(|_error| {
                Failure::Transient(Transient {
                    cause: TransientCause::Io,
                    copy_saved: false,
                    record_room: false,
                    detail: "the account's room could not be looked up".into(),
                })
            })?;
        let (room_id, origin) = match lookup {
            RoomLookup::Known(record) => (record.room_id, record.origin),
            RoomLookup::New { room_id, origin } => (room_id, origin),
        };
        Ok(ClaimRoom {
            room_id,
            origin,
            user_id: who.user_id.clone(),
            email: who.email.clone(),
        })
    }

    /// Decide from the files what the claim does for the account signed in now (PLAN §A.3.3), and finish a claim that
    /// was cut after the move. Before the unlock no record names a room, and nothing is written beside the legacy file
    /// but its `.owner.lock` (made by any earlier version too, and by the holder here).
    pub fn start(&self, who: &Claimant) -> Start {
        let record_before = self.record().ok().flatten();
        let inner = self.start_inner(who);
        // R1(a): the folder goes into the process-wide set only when start() has a definitive answer. Never on
        // a transient — in M1's own case (the record at Copied, the legacy file gone, the room read failing) an
        // open room would migrate its bytes, and the next start() would close the move unfinished. A permanent
        // failure is definitive: the claim is over, and the account opens its empty room.
        let foreign_unfinished = record_before.as_ref().is_some_and(|record| {
            !matches!(record.step, Step::Done | Step::Closed) && !record_is_claimant(record, who)
        });
        let definitive = match &inner {
            // The ruling's item 6: a finish that lands on a transient after the move (the record at
            // Moved or RoomRow) is no definitive answer for the claimer — the move is still
            // unfinished, and the guards' step check is what stands between it and that room open.
            // When the record names somebody else, though, it is definitive for the account asking
            // now: nothing of theirs is unfinished, and the evidence rule still guards the claimer's
            // own room by name. The same holds when finishing that record failed transiently:
            // a non-claimant never loops on another account's move.
            Ok(Start::Finished(Outcome::Transient(transient))) => {
                foreign_unfinished && transient.record_room
            }
            Err(Failure::Transient(transient)) => foreign_unfinished && transient.record_room,
            Ok(_) | Err(Failure::Permanent(_)) => true,
        };
        if definitive {
            started_insert(self.layout.device_dir());
        }
        match inner {
            Ok(start) => start,
            Err(failure) => Start::Failed(match failure {
                Failure::Transient(mut transient) => {
                    if foreign_unfinished {
                        // N4: the non-claimant is told nothing about the other account's data. The
                        // session normally opens its own room instead of showing even this; the
                        // sanitising is the belt under that.
                        transient.copy_saved = false;
                        transient.detail = "the account could not be opened just now".to_owned();
                    }
                    Failure::Transient(transient)
                }
                failure => failure,
            }),
        }
    }

    fn start_inner(&self, who: &Claimant) -> Result<Start, Failure> {
        // One claim of this device folder at a time in this process (C4), from here to the token's end.
        let run = ClaimRun::begin(&self.layout).ok_or_else(|| {
            Failure::Transient(Transient {
                cause: TransientCause::ClaimInProgress,
                copy_saved: false,
                record_room: false,
                detail: "another claim of this device folder is running in this process".into(),
            })
        })?;
        let legacy = self.layout.legacy_database();
        let record = self.record().map_err(store_failure)?;
        // L1, the orchestrator's ruling: the mark protects nothing and can strand a person, so it clears
        // whenever start() will offer an unlock — whenever the record is not moved(). A kill during the copy
        // (record at Unlocked) or before the move (record at Copied, the legacy file present) needs a new
        // unlock, and the person must never lose their fallback because the app was closed at the wrong
        // second. Within one live claim — no start() between the uses — the mark stands: once per unlock
        // offer, and every use is a fresh OS check.
        if record.as_ref().is_none_or(|record| !record.moved()) {
            self.clear_os_login_used();
        }
        let legacy_present = files::exists(&legacy).map_err(io_failure)?;

        // The rows the record's room decides: moved, and the link window (N2). They finish whoever is signed in now:
        // the file is already in the claimer's own room folder. Only a claim that moved its file, or whose room file
        // is provably the legacy file, finishes (C1): a Closed or Done record never does, and neither does a record cut
        // before its move whose room has since got a file of its own.
        if let Some(record) = &record
            && !matches!(record.step, Step::Done | Step::Closed)
            && let Some(room) = record.claim_room()
        {
            let room_file = self.layout.room_database(&room.room_id);
            if files::exists(&room_file).map_err(|error| record_room_failure(io_failure(error)))? {
                if legacy_present
                    && self
                        .same_file(&legacy, &room_file, record)
                        .map_err(|error| record_room_failure(io_failure(error)))?
                {
                    // The backup/copy window is resumed idempotently under the legacy lock.
                    // SQLite's online backup is safe on the live source; the proof is checked
                    // again before the original is renamed aside.
                    let lock = hold_legacy_lock(&legacy).map_err(record_room_failure)?;
                    let copy = files::SafetyCopy {
                        user_version: record.raw_user_version.unwrap_or_default(),
                        raw_sha256: record.raw_sha256.clone().unwrap_or_default(),
                        zip_name: record.zip.clone().unwrap_or_default(),
                        zip_sha256: record.zip_sha256.clone().unwrap_or_default(),
                        proof: record.copy_proof.clone(),
                    };
                    let (aside, room_owner_lock) = if record.step < Step::Moved {
                        let mut settled = record.clone();
                        settled.hash_checked = true;
                        settled.step = Step::Moved;
                        let mut mark_verified = || {
                            self.write_record(&settled)
                                .map_err(|error| store_transient(error, true))
                        };
                        match files::move_into_room(
                            &self.layout,
                            &legacy,
                            &room.room_id,
                            &copy,
                            true,
                            &mut mark_verified,
                        ) {
                            Ok((aside, lock)) => (Some(aside), Some(lock)),
                            Err(transient) => {
                                return Err(record_room_failure(Failure::Transient(transient)));
                            }
                        }
                    } else {
                        // A pre-backup crash image can already be at Moved with the legacy path
                        // still present. finish_after_move owns that compatibility window and
                        // renames it aside after the room proof; re-running the copy here would
                        // demand a safety zip those old records did not carry in the same shape.
                        (None, None)
                    };
                    drop(lock);
                    let mut record = record.clone();
                    let copy_verified = aside.is_some();
                    if let Some(aside) = aside {
                        record.legacy_aside_file = Some(aside);
                    }
                    if copy_verified {
                        // move_into_room returned only after its one logical verification.
                        record.hash_checked = true;
                    }
                    record.step = record.step.max(Step::Moved);
                    self.write_record(&record)
                        .map_err(|error| record_room_failure(store_failure(error)))?;
                    let finished = self.finish_after_move(&room, record);
                    drop(room_owner_lock);
                    return Ok(Start::Finished(record_room_outcome(finished)));
                }
                let moved_here = record.moved()
                    || (!legacy_present
                        && match self.room_is_the_legacy(record, &room_file) {
                            Ok(the_same) => the_same,
                            Err(error) => {
                                tracing::warn!(
                                    step = ?record.step,
                                    %error,
                                    "legacy claim: the room file could not be read; transient, never a close"
                                );
                                return Err(record_room_failure(io_failure(error)));
                            }
                        });
                if moved_here {
                    let outcome =
                        record_room_outcome(self.finish_after_move(&room, record.clone()));
                    let legacy_still_present = files::exists(&legacy)
                        .map_err(|error| record_room_failure(io_failure(error)))?;
                    if !legacy_still_present || !matches!(outcome, Outcome::Done { .. }) {
                        return Ok(Start::Finished(outcome));
                    }
                    // Done now, and a legacy file is there again: it is offered below.
                }
            }
        }
        let record = self.record().map_err(store_failure)?;

        // #527, the ownership ruling: once ANY account has claimed the file — even unfinished,
        // even before the link step — no other account's sign-in takes, moves, reads or is told
        // about it. The link-window finish above already ran for whoever is signed in (it writes
        // the claimant's own room, never this sign-in's); what remains here is the fresh-claim
        // path, and a record that names another claimant closes it. The non-claimant is told
        // Nothing and opens its own empty room; the claimant's move resumes at its own next
        // sign-in. A record that names nobody yet is unclaimed device data (`record_is_claimant`
        // answers true for it), so the first owner sign-in may still claim it, as before.
        if let Some(record) = &record
            && !matches!(record.step, Step::Done | Step::Closed)
            && !record_is_claimant(record, who)
        {
            tracing::info!(
                "the legacy file is another account's unfinished claim; nothing for this sign-in"
            );
            return Ok(Start::Nothing);
        }

        if !legacy_present {
            if let Some(mut record) = record
                && !matches!(record.step, Step::Done | Step::Closed)
                && !matches!(record.failure, Some(RecordedFailure::MovedNotOpened { .. }))
            {
                // No legacy file, and no room file that is it: nothing to claim. Kept for support, never deleted.
                // The claim is over: the computer login is the next claim's again.
                tracing::warn!(step = ?record.step, "legacy claim closed: the legacy file is gone and no room file is it");
                record.step = Step::Closed;
                self.write_record(&record).map_err(store_failure)?;
                self.clear_os_login_used();
            }
            return Ok(Start::Nothing);
        }

        if let Some(mode) = self.mode {
            return Ok(Start::NotHere(mode));
        }
        if who.practice {
            return Ok(Start::NotHere(NotHere::Practice));
        }
        if let Some(Record {
            failure:
                Some(RecordedFailure::Permanent {
                    reason,
                    detail,
                    build,
                    ..
                }),
            ..
        }) = &record
            && build == BUILD
        {
            return Ok(Start::Failed(Failure::Permanent(Permanent {
                reason: *reason,
                detail: detail.clone(),
            })));
        }
        let room = self.claim_room(who)?;
        if self
            .not_mine_rooms()
            .map_err(store_failure)?
            .iter()
            .any(|id| id == room.room_id.as_str())
        {
            return Ok(Start::DeclinedHere);
        }

        // A file seen while the record says moved or done reappeared; a room with data never takes it by a rename.
        let mut offer = record.as_ref().is_some_and(Record::moved);
        let room_file = self.layout.room_database(&room.room_id);
        if !offer && files::exists(&room_file).map_err(io_failure)? {
            let interrupted_move_copy = record.as_ref().is_some_and(|record| {
                record.step == Step::Copied
                    && record.room_id() == Some(room.room_id.clone())
                    && record_is_claimant(record, who)
            });
            if files::room_is_empty(&room_file) {
                // Pristine schema is overwritten in place; nothing is recorded about it.
            } else if interrupted_move_copy {
                // A crash in the online-backup window leaves copy output that need not be a byte
                // prefix of the source (much of it can still be in the room WAL). The durable
                // Copied step is what identifies it. Park it before the session opens the room:
                // opening that partial database would migrate or fail on copy output as though it
                // were room data, and the retry would never reach the credential again. Anything
                // a worker wrote there is preserved aside too, never deleted.
                files::park_partial_room_copy(&room_file, &self.layout.room_dir(&room.room_id))
                    .map_err(io_failure)?;
            } else {
                offer = true;
            }
        }

        // B2b: consumption is keyed by content and room, never inode. A file already consumed into
        // another room is nobody else's claim or offer; consumed into this room it stays this
        // room's offer so the cut-off rename can finish. This also closes the race in which an
        // import commits after Ready was returned but before ReadyClaim::claim moves the file.
        let content_sha256 = files::sha256_file(&legacy).map_err(io_failure)?;
        // Windows finish: a file whose move already finished but whose rename aside was impossible
        // while a holder kept it open (SQLite opens without FILE_SHARE_DELETE) is set aside here once
        // it is free — the bytes still match the move record exactly, so nothing is lost either way.
        if let Some(record) = &record
            && record.step == Step::Done
            && matches!(record.legacy_aside_file.as_deref(), Some(""))
            && record.raw_sha256.as_deref() == Some(content_sha256.as_str())
        {
            if let Some(room_id) = record.room_id()
                && let Some(aside) = files::finish_deferred_aside(
                    &legacy,
                    self.layout.device_dir(),
                    &self.layout.room_dir(&room_id),
                )
            {
                let mut finished = record.clone();
                finished.legacy_aside_file = Some(aside);
                if let Err(error) = self.write_record(&finished) {
                    tracing::warn!("finished deferred legacy aside not recorded: {error}");
                }
                return Ok(Start::Nothing);
            }
        }
        // A file A already moved is marked by the claim record's room and raw content hash. A
        // byte-for-byte reappearance is therefore nothing for every other account: never Ready,
        // never offered, even when no Add-consumption mark exists.
        if let Some(record) = &record
            && record.moved()
            && record.raw_sha256.as_deref() == Some(content_sha256.as_str())
            && record.room.as_deref() != Some(room.room_id.as_str())
        {
            return Ok(Start::Nothing);
        }
        match self
            .offer_consumption_match(&room.room_id, &content_sha256)
            .map_err(store_failure)?
        {
            OfferConsumptionMatch::OtherRoom => return Ok(Start::Nothing),
            OfferConsumptionMatch::Own(_) => offer = true,
            OfferConsumptionMatch::None => {}
        }

        let lock = hold_legacy_lock(&legacy)?;
        let probe = match probe::probe(&self.layout, &legacy) {
            Ok(probe) => probe,
            Err(Failure::Permanent(permanent)) => {
                self.record_permanent(&permanent).map_err(store_failure)?;
                return Err(Failure::Permanent(permanent));
            }
            Err(failure) => return Err(failure),
        };
        let gate = Gate {
            lock,
            probe,
            room,
            _run: run,
        };
        Ok(if offer {
            Start::Offer(if gate.probe.locked() {
                OfferStart::Locked(LockedOffer { gate })
            } else {
                OfferStart::Open(Offer { gate })
            })
        } else if gate.probe.locked() {
            Start::Locked(LockedClaim { gate })
        } else {
            Start::Ready(ReadyClaim {
                gate,
                unlocked_by: UnlockedBy::NoLock,
                owner_pin_phc: None,
            })
        })
    }

    /// Whether `legacy` and `room_file` are the moved file: equal identity (a hard link or
    /// rename), or both exactly the recorded raw bytes. Byte equality is what a copy-window
    /// resume sees; a file with different bytes is never the move, whatever its inode is.
    fn same_file(&self, legacy: &Path, room_file: &Path, record: &Record) -> std::io::Result<bool> {
        if let Some(proof) = &record.copy_proof {
            return Ok(files::logical_copy_matches(legacy, proof)
                && files::logical_copy_matches(room_file, proof));
        }
        if let (Ok(a), Ok(b)) = (
            crate::safe_fs::file_id(legacy),
            crate::safe_fs::file_id(room_file),
        ) && a == b
        {
            return Ok(true);
        }
        Ok(match &record.raw_sha256 {
            Some(raw) => {
                files::sha256_file(legacy)? == *raw && files::sha256_file(room_file)? == *raw
            }
            None => false,
        })
    }

    /// Whether `room_file` is the legacy file moved (C1). ext4 and f2fs reuse freed inode numbers (N1): a deleted
    /// legacy file's inode can land on the account's own new room file, so the recorded identity alone never decides.
    /// Required, all three: the record is cut at Copied (the only step the move can be done but unrecorded at — before
    /// it there is no copy, after it the record says moved), an identity match (a link or a rename keeps it), and the
    /// room file byte for byte the raw file: before step 6 the room is byte-equal to the raw file, so this never
    /// rejects a real move, and a reused inode with any other content never passes.
    fn room_is_the_legacy(&self, record: &Record, room_file: &Path) -> std::io::Result<bool> {
        #[cfg(test)]
        if ROOM_CHECK_ERR.with(std::cell::Cell::get) {
            ROOM_CHECK_ERR.with(|err| err.set(false));
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        // Closed only on a definite mismatch (M1): the step is not Copied, the identity differs, or the hash
        // differs. A read error (an EIO, a sharing violation, an antivirus filter) is not a mismatch: it is
        // transient, or the move would be stranded for good with no room row and no step 6.
        if record.step != Step::Copied {
            return Ok(false);
        }
        if let Some(proof) = &record.copy_proof {
            return Ok(files::logical_copy_matches(room_file, proof));
        }
        let identity_matches = match (record.legacy_file, crate::safe_fs::file_id(room_file)) {
            (Some(recorded), Ok(id)) => recorded == id,
            (None, _) => false,
            (_, Err(error)) => return Err(error),
        };
        #[cfg(test)]
        let identity_matches = identity_matches || SAME_ID.with(std::cell::Cell::get);
        if !identity_matches {
            return Ok(false);
        }
        match record.raw_sha256.as_ref() {
            None => Ok(false),
            Some(raw) => Ok(files::sha256_file(room_file)? == *raw),
        }
    }

    /// Record a permanent failure. Every one of these is before the move (the probe, the copy), so the claim is
    /// over: a pre-move resume needs a new unlock, and the computer login must not stay spent — the person is never
    /// left without their fallback.
    fn record_permanent(&self, permanent: &Permanent) -> Result<(), DeviceStoreError> {
        let mut record = self.record()?.unwrap_or_else(new_record);
        tracing::warn!(reason = ?permanent.reason, "legacy claim: permanent failure: {}", permanent.detail);
        record.failure = Some(RecordedFailure::Permanent {
            reason: permanent.reason,
            detail: permanent.detail.clone(),
            at: now_text(),
            build: BUILD.to_owned(),
        });
        let written = self.write_record(&record);
        if written.is_ok() {
            self.clear_os_login_used();
        }
        written
    }

    fn record_transient(&self, transient: &Transient, step: Step) {
        tracing::warn!(cause = ?transient.cause, ?step, "legacy claim: transient failure: {}", transient.detail);
        let result = (|| {
            let mut record = self.record()?.unwrap_or_else(new_record);
            record.failure = Some(RecordedFailure::Transient {
                cause: transient.cause,
                step,
                at: now_text(),
            });
            self.write_record(&record)
        })();
        if let Err(error) = result {
            tracing::warn!("legacy claim: transient failure not recorded: {error}");
        }
    }

    // -------------------------------------------------------------------------------------------- steps 5 to 8

    /// A legacy credential the person did not type at the claim is never a credential of the
    /// room afterwards: the filing file's admin rows move in with the data, and while no owner
    /// PIN exists they would otherwise BE the lock the next launch asks for — a 4-digit PIN a
    /// recovery-key or computer-login opener never knew, with the written-down key already
    /// spent. `unlocked_by` travels in the record from the end of step 2, so a resume after a
    /// kill decides exactly like the first run. A record written before this rule (no
    /// `unlocked_by`) retires NOTHING and finishes exactly as it always did — the rows it leaves
    /// are the pre-fix behaviour, never a new failure. Typed proofs survive: the PIN only when
    /// the claim was opened by PIN (it is being adopted as the owner PIN), the authenticator
    /// only when opened by authenticator. Client taxpayer rows are never touched: the solo
    /// retirement is only the root taxpayer's row, the help-desk one only the two settings.
    /// Solo or help desk is read from the room's own access_mode row, exactly as the host reads
    /// it — the schema is this crate's own.
    /// The rule after a claim of a locked file: the ONLY old credential that survives is a PIN the
    /// person typed at the claim (it is adopted as the owner PIN). The authenticator is retired
    /// always — also when it was the one typed: it proved the person once, and keeping it is never
    /// safe (a "Just me" file can carry a different secret on each branch profile of the same
    /// taxpayer, the probe accepts any of them, and the v22 migration keeps only the head-office
    /// one: a kept secret can be one the person does not hold). A record without `unlocked_by`
    /// (written by an older build) retires NOTHING. Client rows are never touched. Failure is a
    /// passing error of the fix-ups step: the finish then answers transient, the record is never
    /// written Done with an untyped credential still in the room, and the resume retries.
    fn retire_untyped_legacy_credentials(
        db: &crate::db::Database,
        unlocked_by: Option<UnlockedBy>,
    ) -> Result<(), String> {
        let Some(opened_by) = unlocked_by else {
            return Ok(());
        };
        if let Some(error) = injected(Inject::Retire) {
            return Err(error.to_string());
        }
        let retire_pin = opened_by != UnlockedBy::Pin;
        match db
            .get_setting("access_mode")
            .map_err(|error| error.to_string())?
            .as_deref()
        {
            Some("helpdesk") => {
                if retire_pin {
                    db.delete_setting("app_lock_pin_hash")
                        .map_err(|error| error.to_string())?;
                }
                db.delete_setting("app_totp_secret")
                    .map_err(|error| error.to_string())?;
            }
            Some("solo") => {
                if let Some(root) = db
                    .get_setting("admin_tin_root")
                    .map_err(|error| error.to_string())?
                {
                    if retire_pin {
                        db.set_taxpayer_pin_hash(&root, None)
                            .map_err(|error| error.to_string())?;
                    }
                    db.set_taxpayer_totp_secret(&root, None)
                        .map_err(|error| error.to_string())?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Steps 5–8 for a file already in `room`'s folder. Idempotent: each run picks up where the record says, and the
    /// hash check runs only before step 6 has changed the file.
    fn finish_after_move(&self, room: &ClaimRoom, mut record: Record) -> Outcome {
        let room_file = self.layout.room_database(&room.room_id);
        // #521: a move resumed after a cut-off also moves the safety files beside the old
        // database. The first run already moved them inside move_into_room, so this is a
        // no-op then; a resume after a cut in the link window or before the safety-files
        // step never reaches that call, and whatever remains moves here. Never replacing,
        // one that cannot move stays where it is, logged.
        files::move_safety_files(&self.layout, &self.layout.room_dir(&room.room_id));
        if let Some(RecordedFailure::MovedNotOpened {
            reason,
            detail,
            build,
            ..
        }) = &record.failure
            && (build == BUILD || *reason == MovedNotOpenedReason::HashMismatch)
        {
            // A later build may open it; this one already could not, and a changed file needs support.
            return Outcome::MovedNotOpened(MovedNotOpened {
                room: room.room_id.clone(),
                reason: *reason,
                detail: detail.clone(),
            });
        }
        record.failure = None;
        record.step = record.step.max(Step::Moved);

        // 5. The room row.
        if let Err(error) = self.write_room_row(room) {
            tracing::warn!("legacy claim room row not written: {error}");
            return self.transient_after_move(
                &mut record,
                TransientCause::Io,
                "the room cannot be recorded".into(),
            );
        }
        record.step = record.step.max(Step::RoomRow);
        if let Err(_error) = self.write_record(&record) {
            return self.transient_after_move(
                &mut record,
                TransientCause::Io,
                "the claim record cannot be written".into(),
            );
        }
        cut(Cut::AfterRoomRow);

        // 7, first half: the copy proof, before step 6 changes the file. An
        // online-backup move reaches here only with `hash_checked` already settled by
        // the verify step in step 4; it is never proved again against a live room.
        // Byte equality remains only as the compatibility fallback for a record written
        // by the pre-backup mover.
        if !record.hash_checked {
            if record.copy_proof.is_some() {
                return self.transient_after_move(
                    &mut record,
                    TransientCause::Io,
                    "the claim record does not say the copy was verified".into(),
                );
            }
            let matches = match files::sha256_file(&room_file) {
                Ok(hash) => record.raw_sha256.as_deref() == Some(hash.as_str()),
                Err(error) => {
                    tracing::warn!("legacy claim room hash not read: {error}");
                    return self.transient_after_move(
                        &mut record,
                        io_cause(&error),
                        "the room copy cannot be checked".into(),
                    );
                }
            };
            if !matches {
                return self.moved_not_opened(
                    &mut record,
                    room,
                    MovedNotOpenedReason::HashMismatch,
                    "the room file is not the database that was copied".into(),
                );
            }
            record.hash_checked = true;
            record.step = record.step.max(Step::HashChecked);
            if let Err(_error) = self.write_record(&record) {
                return self.transient_after_move(
                    &mut record,
                    TransientCause::Io,
                    "the claim record cannot be written".into(),
                );
            }
        }
        cut(Cut::AfterHashChecked);

        // 6. The fixups, then 7's open check.
        let room_lock = match crate::db::hold_owner_lock(&room_file) {
            Ok(lock) => lock,
            Err(_error) => {
                return self.transient_after_move(
                    &mut record,
                    TransientCause::OwnerLockHeld,
                    "the room database is open elsewhere".into(),
                );
            }
        };
        // Run again whenever the open check is not recorded yet (C6): the room file is at synchronous = NORMAL, so a
        // power cut can lose fix-ups the record (at FULL) already calls done. Every fix-up is idempotent.
        if record.step < Step::OpenChecked {
            match self.fixups(&room_file, room, &record) {
                Ok(()) => {}
                Err(StepFailure::Passing(cause, detail)) => {
                    return self.transient_after_move(&mut record, cause, detail);
                }
                Err(StepFailure::Moved(reason, detail)) => {
                    return self.moved_not_opened(&mut record, room, reason, detail);
                }
            }
            record.step = record.step.max(Step::Fixed);
            if let Err(_error) = self.write_record(&record) {
                return self.transient_after_move(
                    &mut record,
                    TransientCause::Io,
                    "the claim record cannot be written".into(),
                );
            }
        }
        cut(Cut::AfterFixups);
        match open_check(&room_file) {
            Ok(()) => {}
            Err(StepFailure::Passing(cause, detail)) => {
                return self.transient_after_move(&mut record, cause, detail);
            }
            Err(StepFailure::Moved(reason, detail)) => {
                return self.moved_not_opened(&mut record, room, reason, detail);
            }
        }
        drop(room_lock);
        record.open_checked = true;
        record.step = Step::OpenChecked;
        if let Err(_error) = self.write_record(&record) {
            return self.transient_after_move(
                &mut record,
                TransientCause::Io,
                "the claim record cannot be written".into(),
            );
        }
        cut(Cut::AfterOpenChecked);

        // The normal online-backup move has already renamed the proven legacy file aside.
        // This fallback completes a resume image written by the pre-backup mover; it is still
        // a rename, never a delete.
        let legacy = self.layout.legacy_database();
        if files::exists(&legacy).unwrap_or(false) {
            match files::rename_legacy_aside(
                &legacy,
                self.layout.device_dir(),
                &self.layout.room_dir(&room.room_id),
            ) {
                Ok(aside) => {
                    if record.legacy_aside_file.is_none() {
                        record.legacy_aside_file = Some(aside);
                    }
                }
                Err(transient) => {
                    return self.transient_after_move(
                        &mut record,
                        transient.cause,
                        transient.detail,
                    );
                }
            }
        }

        // 8. Done. The accounts that said "Not mine" are forgotten: there is no legacy file left to say it to.
        record.step = Step::Done;
        record.done_at = Some(now_text());
        record.owner_pin_phc = None;
        if let Err(_error) = self.write_record(&record) {
            return self.transient_after_move(
                &mut record,
                TransientCause::Io,
                "the claim record cannot be written".into(),
            );
        }
        let _ = self.set_migration_value(NOT_MINE_KEY, "[]");
        // The claim is done: the computer login is the next claim's again, never spent forever.
        self.clear_os_login_used();
        tracing::info!(room = %room.room_id, "legacy claim done");
        Outcome::Done {
            room: room.room_id.clone(),
            unlocked_by: record.unlocked_by.unwrap_or(UnlockedBy::NoLock),
            restored: files::moved_item_count(&room_file),
            kept: 0,
            skipped: 0,
        }
    }

    fn write_room_row(&self, room: &ClaimRoom) -> Result<(), DeviceStoreError> {
        match self.store.find_room(&room.origin, &room.user_id)? {
            Some(existing) if existing.room_id == room.room_id => {
                self.store.conn().execute(
                    "UPDATE rooms SET from_legacy = 1 WHERE room_id = ?1",
                    params![room.room_id.as_str()],
                )?;
                Ok(())
            }
            Some(existing) => Err(DeviceStoreError::Io(std::io::Error::other(format!(
                "the account already has the room {}",
                existing.room_id
            )))),
            None => self.store.add_room(&RoomRecord {
                room_id: room.room_id.clone(),
                origin: room.origin.clone(),
                user_id: room.user_id.clone(),
                email: room.email.clone(),
                created_at: now_text(),
                from_legacy: true,
                practice: false,
            }),
        }
    }

    /// Step 6 (PLAN §A.3.2): the room file in one transaction after this build's open, then `device.db`. Each write is
    /// idempotent.
    fn fixups(
        &self,
        room_file: &Path,
        room: &ClaimRoom,
        record: &Record,
    ) -> Result<(), StepFailure> {
        if let Some(error) = injected(Inject::Open) {
            return Err(db_failure(
                MovedNotOpenedReason::Open,
                crate::db::DbError::Io(error),
            ));
        }
        let db = Database::open(room_file)
            .map_err(|error| db_failure(MovedNotOpenedReason::Open, error))?;
        // Power loss, not process death, is the danger here: the room runs at synchronous = NORMAL
        // (db/mod.rs), so commits can sit in the WAL unsynced while the claim record — device.db, at
        // FULL — already calls step 6 done. A cut in that window loses the fix-ups and the retire
        // for good. This connection therefore commits at FULL: what step 6 writes is on disk before
        // the record may advance, and the checkpoint below puts the bytes in the database file
        // itself. Process kills are unaffected either way (the WAL survives them).
        if let Err(error) = db.conn.execute_batch("PRAGMA synchronous = FULL") {
            return Err(db_failure(
                MovedNotOpenedReason::Open,
                crate::db::DbError::Sqlite(error),
            ));
        }
        let fixed = (|| -> Result<(Vec<(String, String)>, bool), crate::db::DbError> {
            #[cfg(test)]
            if injected(Inject::Fixups).is_some() {
                return Err(sqlite_full());
            }
            let transaction = db.conn.unchecked_transaction()?;
            transaction.execute(
                "DELETE FROM settings WHERE key = ?1",
                params![OBSOLETE_SERVER_URL_SETTING],
            )?;
            let mode: Option<String> = transaction
                .query_row(
                    "SELECT value FROM settings WHERE key = 'access_mode'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let hand_to_clients = if mode.as_deref() == Some("helpdesk") {
                "on"
            } else {
                "off"
            };
            transaction.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
                params![HAND_TO_CLIENTS_SETTING, hand_to_clients],
            )?;
            let mut device_values = Vec::new();
            for key in DEVICE_SETTING_KEYS {
                if let Some(value) = transaction
                    .query_row(
                        "SELECT value FROM settings WHERE key = ?1",
                        params![key],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?
                {
                    device_values.push((key.to_owned(), value));
                }
            }
            transaction.commit()?;
            crate::restore_guard::mark_restored_rows_pending(room_file)
                .map_err(crate::db::DbError::Io)?;
            crate::import::demote_restored_queued_returns(&db)?;
            // The marker's unlink is the LAST room-side act of the step, after the durability
            // checkpoint below: a power cut may never lose the demotion while the marker that
            // would repeat it is already gone. Holding it past the checkpoint is always safe —
            // a surviving marker only repeats the demotion at the next worker launch.
            let clear_marker = !crate::import::queued_send_evidence_pending(&db)?;
            if !clear_marker {
                tracing::info!("legacy claim: moved queued rows carry send evidence; sending stays held for reconciliation");
            }
            Ok((device_values, clear_marker))
        })()
        .map_err(|error| {
            db_failure(MovedNotOpenedReason::Fixups, error)
        })?;
        let (fixed, clear_marker) = fixed;
        // The untyped legacy credentials retire in this same fix-ups write into the room, ahead of
        // every Done: a failure is passing — transient, the record not Done, the resume retries —
        // exactly what a failed adoption of the typed PIN below answers today. The two writes
        // cannot share one transaction: the adoption is a device-store row, this is the room file.
        if let Err(detail) = Self::retire_untyped_legacy_credentials(&db, record.unlocked_by) {
            return Err(StepFailure::Passing(TransientCause::Io, detail));
        }
        // The retire is the step's last room write: checkpoint the WAL into the database file and
        // truncate it, so even a close that no other connection outlives cannot leave the step's
        // bytes only in a side file. The result row is checked — busy or an error is the same
        // passing failure as the retire's: transient, not Done, retried at the resume.
        if let Some(error) = injected(Inject::Checkpoint) {
            return Err(StepFailure::Passing(TransientCause::Io, error.to_string()));
        }
        let checkpoint = db
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                row.get::<_, i64>(0)
            });
        match checkpoint {
            Ok(0) => {
                #[cfg(any(test, feature = "test-support"))]
                FIXUP_CHECKPOINTS_FOR_TEST.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(_) => {
                // Busy is not a failure: FULL already made every write of the step durable, and a
                // busy answer only means another connection (the session's own open room among
                // them) still reads — the frames checkpoint at the next quiet moment instead.
                tracing::info!(
                    "legacy claim: the step-6 checkpoint was busy; the writes are durable regardless"
                );
                #[cfg(any(test, feature = "test-support"))]
                FIXUP_CHECKPOINTS_FOR_TEST.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Err(error) => {
                return Err(StepFailure::Passing(TransientCause::Io, error.to_string()));
            }
        }
        // Durable now: the marker may go.
        if clear_marker {
            let _ = crate::restore_guard::clear_restored_rows_pending(room_file);
        }
        drop(db);

        let device = (|| -> Result<(), DeviceStoreError> {
            #[cfg(feature = "test-support")]
            if FAIL_DEVICE_ROWS_FOR_TEST.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(DeviceStoreError::Io(std::io::Error::from(
                    std::io::ErrorKind::StorageFull,
                )));
            }
            if let Some(error) = injected(Inject::DeviceRows) {
                return Err(DeviceStoreError::Io(error));
            }
            let conn = self.store.conn();
            for (key, value) in &fixed {
                conn.execute(
                    "INSERT INTO device_settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
                    params![key, value],
                )?;
            }
            conn.execute(
                "INSERT INTO owner_lock (room_id, pin_phc, set_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(room_id) DO NOTHING",
                params![
                    room.room_id.as_str(),
                    record_pin_phc(record),
                    record_pin_phc(record).map(|_| now_text())
                ],
            )?;
            Ok(())
        })();
        // The device store's rows are not the room file's: any failure there is passing.
        device.map_err(|error| {
            let cause = match &error {
                DeviceStoreError::Io(io) => io_cause(io),
                DeviceStoreError::Sqlite(sqlite) => {
                    sqlite_cause(sqlite).unwrap_or(TransientCause::Io)
                }
                _ => TransientCause::Io,
            };
            StepFailure::Passing(cause, "the device store cannot be used".into())
        })
    }

    fn moved_not_opened(
        &self,
        record: &mut Record,
        room: &ClaimRoom,
        reason: MovedNotOpenedReason,
        detail: String,
    ) -> Outcome {
        tracing::warn!(?reason, room = %room.room_id, "legacy claim: moved, not opened: {detail}");
        record.failure = Some(RecordedFailure::MovedNotOpened {
            reason,
            detail: detail.clone(),
            at: now_text(),
            build: BUILD.to_owned(),
        });
        if let Err(error) = self.write_record(record) {
            tracing::warn!("legacy claim: moved-not-opened not recorded: {error}");
        }
        Outcome::MovedNotOpened(MovedNotOpened {
            room: room.room_id.clone(),
            reason,
            detail,
        })
    }

    fn transient_after_move(
        &self,
        record: &mut Record,
        cause: TransientCause,
        detail: String,
    ) -> Outcome {
        let transient = Transient {
            cause,
            copy_saved: true,
            record_room: false,
            detail,
        };
        self.record_transient(&transient, record.step);
        Outcome::Transient(transient)
    }

    // -------------------------------------------------------------------------------------------- launches and the zip

    /// At every launch (A3a's call): sweep the scratch folder (a probe cut short leaves no copy) and stray `.partial`
    /// zips.
    pub fn sweep(&self) {
        // Never under a running claim's feet (C4): its scratch copy and `.partial` zip are live.
        if let Some(_run) = ClaimRun::begin(&self.layout) {
            files::sweep_scratch(&self.layout);
        }
    }

    /// Count `today` (the local calendar day) as a launch day, once the claim is done (PLAN §A.3.8).
    pub fn note_launch(&self, today: NaiveDate) -> Result<(), DeviceStoreError> {
        let Some(mut record) = self.record()? else {
            return Ok(());
        };
        if record.step != Step::Done {
            return Ok(());
        }
        let day = today.format("%Y-%m-%d").to_string();
        let done_day = record
            .done_at
            .as_deref()
            .and_then(|done| DateTime::parse_from_rfc3339(done).ok())
            .map(|done| done.with_timezone(&chrono::Local).date_naive());
        if done_day == Some(today) || record.launch_days.contains(&day) {
            return Ok(());
        }
        record.launch_days.push(day);
        record.launch_days.sort();
        self.write_record(&record)
    }

    /// The claimed room was opened (A3a's room open).
    pub fn note_room_opened(&self, room: &RoomId) -> Result<(), DeviceStoreError> {
        let Some(mut record) = self.record()? else {
            return Ok(());
        };
        if record.step != Step::Done
            || record.room.as_deref() != Some(room.as_str())
            || record.room_opened_since
        {
            return Ok(());
        }
        record.room_opened_since = true;
        self.write_record(&record)
    }

    /// Whether the pre-rooms zip may go now (PLAN §A.3.8): 30 days by the wall clock since done, launches on 5
    /// distinct days, both run-time checks recorded, no failure state (no failure in the record, no legacy file waiting
    /// as an offer), and the room opened since. `Err` says why it is kept.
    pub fn zip_due(&self, now: DateTime<Utc>) -> Result<Vec<PathBuf>, ZipKept> {
        let record = self.record().ok().flatten().ok_or(ZipKept::NoClaim)?;
        if record.zip_deleted_at.is_some() {
            return Err(ZipKept::AlreadyDeleted);
        }
        if record.step != Step::Done {
            return Err(ZipKept::NotDone);
        }
        if record.failure.is_some() {
            return Err(ZipKept::FailureState);
        }
        if !(record.hash_checked && record.open_checked) {
            return Err(ZipKept::ChecksMissing);
        }
        if files::exists(&self.layout.legacy_database()).unwrap_or(true) {
            return Err(ZipKept::OfferWaiting);
        }
        let done = record
            .done_at
            .as_deref()
            .and_then(|done| DateTime::parse_from_rfc3339(done).ok())
            .ok_or(ZipKept::NotDone)?;
        if now.signed_duration_since(done) < chrono::Duration::days(ZIP_KEEP_DAYS) {
            return Err(ZipKept::TooSoon {
                until: done.with_timezone(&Utc) + chrono::Duration::days(ZIP_KEEP_DAYS),
            });
        }
        if record.launch_days.len() < ZIP_KEEP_LAUNCH_DAYS {
            return Err(ZipKept::TooFewLaunchDays(record.launch_days.len()));
        }
        if !record.room_opened_since {
            return Err(ZipKept::RoomNotOpened);
        }
        let room = record
            .room
            .as_deref()
            .and_then(crate::rooms::RoomId::parse)
            .ok_or(ZipKept::NoClaim)?;
        Ok(files::pre_rooms_zips_in(&self.layout.room_dir(&room)))
    }

    /// Delete the pre-rooms zips when [`LegacyClaim::zip_due`] says so; the deletion is logged and recorded.
    pub fn delete_zip_if_due(&self, now: DateTime<Utc>) -> Result<Vec<PathBuf>, ZipKept> {
        let zips = self.zip_due(now)?;
        let sync_folder = zips
            .first()
            .and_then(|zip| zip.parent().map(Path::to_path_buf));
        let mut deleted = Vec::new();
        for zip in zips {
            match std::fs::remove_file(&zip) {
                Ok(()) => {
                    tracing::info!(zip = %zip.display(), "pre-rooms safety copy deleted (30 days, 5 launch days, both checks)");
                    deleted.push(zip);
                }
                Err(error) => {
                    tracing::warn!(zip = %zip.display(), "pre-rooms safety copy not deleted: {error}")
                }
            }
        }
        if let Some(parent) = sync_folder {
            let _ = crate::safe_fs::sync_dir(&parent);
        }
        if let Ok(Some(mut record)) = self.record() {
            record.zip_deleted_at = Some(now.to_rfc3339());
            let _ = self.write_record(&record);
        }
        Ok(deleted)
    }
}

/// Why the pre-rooms zip is kept (PLAN §A.3.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipKept {
    NoClaim,
    AlreadyDeleted,
    NotDone,
    FailureState,
    ChecksMissing,
    OfferWaiting,
    TooSoon { until: DateTime<Utc> },
    TooFewLaunchDays(usize),
    RoomNotOpened,
}

// ------------------------------------------------------------------------------------------------ the tokens

/// What a claim or an offer holds from its start to its end: the legacy owner lock (M4), the probe, the account.
struct Gate {
    lock: OwnerLock,
    probe: probe::Probe,
    room: ClaimRoom,
    /// This process's claim of the device folder (C4), released with the token.
    _run: ClaimRun,
}

/// The device folders with a claim running in this process (C4). The legacy owner lock is re-entrant within a
/// process ([`crate::db::hold_owner_lock`]), so it keeps out only other processes; this keeps two runs of one process
/// (the launch resume and the sign-in call) from overlapping: their `.partial` zips, scratch copies and record writes
/// would otherwise race. A3a closes its own connection to the legacy file before it starts a claim.
static RUNNING: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// One running claim of a device folder; the folder is free again when it is dropped (also through an unwind).
struct ClaimRun(PathBuf);

impl ClaimRun {
    /// `None` while another claim of the same device folder runs in this process.
    fn begin(layout: &Layout) -> Option<Self> {
        let key = layout
            .device_dir()
            .canonicalize()
            .unwrap_or_else(|_| layout.device_dir().to_path_buf());
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Never build the guard on a refusal: dropping it would lock `RUNNING` again while it is held here.
        if running.insert(key.clone()) {
            Some(Self(key))
        } else {
            None
        }
    }
}

impl Drop for ClaimRun {
    fn drop(&mut self) {
        RUNNING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.0);
    }
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gate")
            .field("room", &self.room.room_id)
            .field("kinds", &self.probe.kinds())
            .finish_non_exhaustive()
    }
}

impl Gate {
    /// Check a credential against the probe's values (PLAN §A.3.1). A client taxpayer's PIN never opens the file.
    /// One try at the legacy unlock under B1's persisted limit (C5): the PIN, the authenticator code and the
    /// recovery key each count in `pin_attempts('', 'legacy')`, in B1's order (refuse during a wait, check, commit,
    /// then answer), so no caller can try without limit. The check reads only the probe's values in memory; nothing
    /// inside it takes a store or another lock (B1's lock-order rule). "Use this computer's login" is the operating
    /// system's own check, with its own limit, and once per unlock offer: every use is a fresh OS check, and a
    /// missing proof counts here too. The once is cleared when the claim ends (at Done, at Closed, in `clear_permanent`, on any
    /// failure before the move) and whenever `start()` will offer an unlock again, never spent forever.
    fn try_credential(
        &self,
        claim: &LegacyClaim,
        credential: &LegacyCredential<'_>,
    ) -> Result<UnlockedBy, RefusedReason> {
        let store = crate::rooms::DeviceStoreRef::File(claim.layout.clone());
        let mut unlocked_by = None;
        let attempt = crate::owner_lock::guarded(
            &store,
            &crate::owner_lock::AttemptKey::legacy(),
            &crate::boot_clock::read(),
            || {
                unlocked_by = self.check(claim, credential);
                Ok::<bool, std::convert::Infallible>(unlocked_by.is_some())
            },
        );
        match attempt {
            Ok(crate::owner_lock::Attempt::Matched) => {
                unlocked_by.ok_or(RefusedReason::Wrong { wait_started: None })
            }
            Ok(crate::owner_lock::Attempt::Missed { wait }) => {
                Err(RefusedReason::Wrong { wait_started: wait })
            }
            Ok(crate::owner_lock::Attempt::Waiting(wait)) => Err(RefusedReason::Waiting(wait)),
            Err(crate::owner_lock::GuardError::Store(error)) => {
                Err(RefusedReason::Unanswered(error.to_string()))
            }
            Err(crate::owner_lock::GuardError::Check(never)) => match never {},
        }
    }

    fn check(&self, claim: &LegacyClaim, credential: &LegacyCredential<'_>) -> Option<UnlockedBy> {
        match credential {
            LegacyCredential::Pin(pin) => self.probe.pin_matches(pin).then_some(UnlockedBy::Pin),
            LegacyCredential::AuthenticatorCode(code) => self
                .probe
                .code_matches(code)
                .then_some(UnlockedBy::Authenticator),
            LegacyCredential::RecoveryKey(key) => self
                .probe
                .recovery_key_matches(key)
                .then_some(UnlockedBy::RecoveryKey),
            LegacyCredential::ComputerLogin { proven } => {
                let unused = !claim.os_login_used().unwrap_or(true);
                if *proven
                    && unused
                    && claim
                        .set_migration_value(OS_LOGIN_USED_KEY, &now_text())
                        .is_ok()
                {
                    Some(UnlockedBy::ComputerLogin)
                } else {
                    None
                }
            }
        }
    }

    /// "Not mine" (ruled): nothing was written beside the legacy file, the lock goes, and this account is not offered
    /// the page again. The record goes too (it names no room of this round).
    fn not_mine(self, claim: &LegacyClaim) -> Result<(), DeviceStoreError> {
        let mut rooms = claim.not_mine_rooms()?;
        if !rooms.iter().any(|id| id == self.room.room_id.as_str()) {
            rooms.push(self.room.room_id.as_str().to_owned());
        }
        claim.set_migration_value(
            NOT_MINE_KEY,
            &serde_json::to_string(&rooms).unwrap_or_default(),
        )?;
        if claim.record()?.is_some_and(|record| !record.moved()) {
            claim.delete_record()?;
        }
        drop(self.lock);
        Ok(())
    }
}

/// The legacy file holds a credential: the legacy unlock page (A3a-2) asks for it.
#[derive(Debug)]
pub struct LockedClaim {
    gate: Gate,
}

/// A try that did not open the file: why ([`Refused::reason`]), and the page back for the next try
/// ([`Refused::into_inner`]). Every try was counted by the limiter (C5), so handing the page back opens nothing.
#[derive(Debug)]
pub struct Refused<T> {
    page: Box<T>,
    reason: RefusedReason,
}

/// Why a try at the legacy unlock did not open the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusedReason {
    /// Not the old credential; `wait_started`: the wait this miss began (after every 6th in a row).
    Wrong {
        wait_started: Option<std::time::Duration>,
    },
    /// A wait is running: nothing was checked or counted.
    Waiting(std::time::Duration),
    /// The limit could not be read or the result committed: no answer (try again).
    Unanswered(String),
}

impl<T> Refused<T> {
    pub fn reason(&self) -> &RefusedReason {
        &self.reason
    }

    pub fn into_inner(self) -> T {
        *self.page
    }
}

impl LockedClaim {
    /// Which ways in the file has: the page offers only these.
    pub fn kinds(&self) -> CredentialKinds {
        self.gate.probe.kinds()
    }

    /// Offer "Use this computer's login" (A3a-2): only until it was used once for this unlock offer. Every use
    /// is a fresh OS check: the used mark is cleared when the claim ends — at Done, at Closed, in
    /// `clear_permanent`, on any failure before the move — and whenever `start()` will offer an unlock again, so
    /// it is offered again in the next claim and after any kill.
    pub fn offers_computer_login(&self, claim: &LegacyClaim) -> bool {
        !claim.os_login_used().unwrap_or(true)
    }

    /// The old credential opens it: the claim may run, for this account only (N3).
    pub fn unlock(
        self,
        claim: &LegacyClaim,
        credential: LegacyCredential<'_>,
    ) -> Result<ReadyClaim, Refused<Self>> {
        match self.gate.try_credential(claim, &credential) {
            Ok(unlocked_by) => Ok(ReadyClaim {
                gate: self.gate,
                unlocked_by,
                owner_pin_phc: None,
            }),
            Err(reason) => Err(Refused {
                page: Box::new(self),
                reason,
            }),
        }
    }

    /// "Not mine": the file stays exactly as it is; this account gets an empty room.
    pub fn not_mine(self, claim: &LegacyClaim) -> Result<(), DeviceStoreError> {
        self.gate.not_mine(claim)
    }
}

/// The claim may run: no credential, or the old one passed.
#[derive(Debug)]
pub struct ReadyClaim {
    gate: Gate,
    unlocked_by: UnlockedBy,
    owner_pin_phc: Option<PinPhc>,
}

impl ReadyClaim {
    pub fn unlocked_by(&self) -> UnlockedBy {
        self.unlocked_by
    }

    pub fn room(&self) -> &RoomId {
        &self.gate.room.room_id
    }

    /// The owner PIN step 6 writes: the PHC string of the PIN typed at the legacy unlock, hashed by the owner-PIN store
    /// (§B.1). Without one, `owner_lock.pin_phc` stays empty and Set PIN follows.
    pub fn with_owner_pin_phc(mut self, phc: String) -> Self {
        self.owner_pin_phc = Some(PinPhc(phc));
        self
    }

    /// Run the claim: steps 2 (its record), 3, 4, then 5–8.
    pub fn claim(self, claim: &LegacyClaim) -> Outcome {
        let ReadyClaim {
            gate,
            unlocked_by,
            owner_pin_phc,
        } = self;
        let Gate {
            lock,
            probe,
            room,
            _run: run,
        } = gate;
        let legacy = claim.layout.legacy_database();

        // The file is the one probed (the lock was held since).
        match crate::safe_fs::file_id(&legacy) {
            Ok(id) if Some(id) == probe.identity() => {}
            Ok(_) | Err(_) => {
                return claim.failed(
                    Transient {
                        cause: TransientCause::FileChanged,
                        copy_saved: false,
                        record_room: false,
                        detail: "the legacy file is not the one probed".into(),
                    },
                    Step::Started,
                );
            }
        }

        // B2b: the file may have been consumed by the offer path after this Ready was decided.
        // Recheck the content-keyed mark before the record or the move begins; the next start then
        // shows this room the offer that finishes the rename.
        let content_sha256 = match files::sha256_file(&legacy) {
            Ok(sha256) => sha256,
            Err(_error) => {
                return Outcome::Transient(Transient {
                    cause: TransientCause::Io,
                    copy_saved: false,
                    record_room: false,
                    detail: "the legacy file could not be read".into(),
                });
            }
        };
        match claim.offer_consumption_match(&room.room_id, &content_sha256) {
            Ok(OfferConsumptionMatch::None) => {}
            Ok(_) => {
                return Outcome::Transient(Transient {
                    cause: TransientCause::FileChanged,
                    copy_saved: false,
                    record_room: false,
                    detail: "the legacy file was already added to a room; start again".into(),
                });
            }
            Err(error) => return claim.failed(store_transient(error, false), Step::Started),
        }

        // End of step 2: the record names this account's room, and only now (N3).
        let mut record = match claim.record() {
            // A claim that already moved its file owns its record (and its zip's lifetime): a new file is offered,
            // never claimed over it ([`LegacyClaim::start`] gives no ReadyClaim then).
            Ok(Some(record)) if record.moved() => {
                return Outcome::Transient(Transient {
                    cause: TransientCause::FileChanged,
                    copy_saved: false,
                    record_room: false,
                    detail: "a finished claim's record is in place; start again".into(),
                });
            }
            Ok(record) => record.unwrap_or_else(new_record),
            Err(error) => return claim.failed(store_transient(error, false), Step::Started),
        };
        record.room = Some(room.room_id.as_str().to_owned());
        record.origin = Some(room.origin.clone());
        record.user_id = Some(room.user_id.clone());
        record.email = room.email.clone();
        record.unlocked_by = Some(unlocked_by);
        record.legacy_file = probe.identity();
        record.os_login_used = unlocked_by == UnlockedBy::ComputerLogin || record.os_login_used;
        record.failure = None;
        record.step = Step::Unlocked;
        record.hash_checked = false;
        record.open_checked = false;
        record.owner_pin_phc = owner_pin_phc;
        if let Err(error) = claim.write_record(&record) {
            return claim.failed(store_transient(error, false), Step::Unlocked);
        }
        cut(Cut::AfterUnlockRecorded);

        // A moved database is no more a send than a restored one. Mark its send
        // evidence before the safety copy is taken and long before the file is linked:
        // the copy, the move and the hash all agree on exactly those bytes.
        if let Err(error) = crate::import::hold_restored_queued_rows(&legacy) {
            return claim.failed(
                Transient {
                    cause: TransientCause::Io,
                    copy_saved: false,
                    record_room: false,
                    detail: error.to_string(),
                },
                Step::Unlocked,
            );
        }

        // Whether this same claimant's earlier attempt already entered the room-copy window.
        // The durable Copied step is proof that non-pristine output at this room path may be that
        // attempt's partial SQLite backup, even though it is not proof the copy finished.
        let copy_output_may_exist = record.step == Step::Copied;

        // 3. The raw safety copy.
        let copy = match files::raw_safety_copy(&claim.layout, &room, &legacy) {
            Ok(copy) => copy,
            Err(files::CopyError::Permanent(permanent)) => {
                let _ = claim.record_permanent(&permanent);
                return Outcome::Permanent(permanent);
            }
            Err(files::CopyError::Transient(transient)) => {
                return claim.failed(transient, Step::Unlocked);
            }
        };
        // Copied names the verified safety copy, never proof that the room copy finished. Only
        // the Moved record written after verification closes that window.
        record.raw_user_version = Some(copy.user_version);
        record.raw_sha256 = Some(copy.raw_sha256.clone());
        record.zip = Some(copy.zip_name.clone());
        record.zip_sha256 = Some(copy.zip_sha256.clone());
        record.copy_proof = copy.proof.clone();
        record.legacy_aside_file = None;
        record.step = Step::Copied;
        if let Err(error) = claim.write_record(&record) {
            return claim.failed(store_transient(error, true), Step::Copied);
        }
        cut(Cut::AfterCopyRecorded);

        // 4. The online-backup copy, its logical proof settled in the record, then
        // the rename aside. The pre-rename record write is what closes the crash window:
        // after it no step ever asks whether the live room still equals the copy.
        let mut settled = record.clone();
        settled.hash_checked = true;
        settled.step = Step::Moved;
        let mut mark_verified = || {
            claim
                .write_record(&settled)
                .map_err(|error| store_transient(error, true))
        };
        let (aside, room_owner_lock) = match files::move_into_room(
            &claim.layout,
            &legacy,
            &room.room_id,
            &copy,
            copy_output_may_exist,
            &mut mark_verified,
        ) {
            Ok(result) => result,
            Err(transient) => return claim.failed(transient, Step::Copied),
        };
        record.legacy_aside_file = Some(aside);
        // The settled proof was already written before the original was renamed aside;
        // finish_after_move never re-proves the live room.
        record.hash_checked = true;
        record.step = Step::Moved;
        if let Err(error) = claim.write_record(&record) {
            // The files say "moved"; the next start finishes from them.
            return claim.failed(store_transient(error, true), Step::Moved);
        }
        cut(Cut::AfterMoveRecorded);
        // The owner lock goes with the move (PLAN §A.3.2 step 4); the whole-run hold, if any, keeps its own.
        drop(lock);

        let outcome = claim.finish_after_move(&room, record);
        drop(room_owner_lock);
        drop(run);
        outcome
    }
}

/// The offer of a legacy file that reappeared, or of one an account with data meets (§A.3.5, §A.3.6), when the file
/// holds a credential: the legacy unlock comes before "Add" (N1).
#[derive(Debug)]
pub struct LockedOffer {
    gate: Gate,
}

impl LockedOffer {
    pub fn kinds(&self) -> CredentialKinds {
        self.gate.probe.kinds()
    }

    pub fn unlock(
        self,
        claim: &LegacyClaim,
        credential: LegacyCredential<'_>,
    ) -> Result<Offer, Refused<Self>> {
        match self.gate.try_credential(claim, &credential) {
            Ok(_) => Ok(Offer { gate: self.gate }),
            Err(reason) => Err(Refused {
                page: Box::new(self),
                reason,
            }),
        }
    }

    pub fn not_mine(self, claim: &LegacyClaim) -> Result<(), DeviceStoreError> {
        self.gate.not_mine(claim)
    }
}

/// How an offer starts.
#[derive(Debug)]
pub enum OfferStart {
    /// The unlock first.
    Locked(LockedOffer),
    /// "Tax profiles from an older version of Buwiz Forms were found on this device." Add · Not now.
    Open(Offer),
}

/// "Tax profiles from an older version of Buwiz Forms were found on this device." **Add them to this account** · **Not
/// now** (§A.3.6). Dropping it is "Not now": the file stays, and is offered again at the next launch.
#[derive(Debug)]
pub struct Offer {
    gate: Gate,
}

/// What "Add" did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// The profiles the archive carried into the room.
    pub profiles: usize,
    /// Rows and records the import wrote.
    pub restored: u32,
    /// Rows and records left because the room already had the same or newer version.
    pub kept: u32,
    /// Rows and records that could not be matched or read, or were kept out mid-send.
    pub skipped: u32,
    /// What the legacy file is called now (in the device folder).
    pub offered_file: PathBuf,
}

impl Offer {
    /// "No": this account never takes the file; it stays exactly where it is and is not offered
    /// to this account again.
    pub fn not_mine(self, claim: &LegacyClaim) -> Result<(), DeviceStoreError> {
        self.gate.not_mine(claim)
    }

    /// The words of the offer (ruled).
    pub const MESSAGE: &'static str =
        "Tax profiles from an older version of Buwiz Forms were found on this device.";

    /// The room this verified offer is allowed to write. A session or slot switch never widens it.
    pub fn room(&self) -> &RoomId {
        &self.gate.room.room_id
    }

    /// The whole-profile export of the file imported into `room`, then the file renamed aside.
    /// The content-keyed consumption record makes a repeated add, a crash mid-add and another
    /// account's claim explicit instead of duplicating profiles.
    pub fn add(self, claim: &LegacyClaim, room: &Database) -> Result<Added, Failure> {
        let added = files::add_offered(claim, room, &self.gate.room, self.gate.probe.identity());
        drop(self.gate.lock);
        added
    }
}

#[cfg(any(test, debug_assertions))]
#[doc(hidden)]
pub use files::{cut_next_offer_after_importing_mark_for_test, fail_next_offer_rename_for_test};

// ------------------------------------------------------------------------------------------------ helpers

impl LegacyClaim {
    /// A transient failure of the claim run. Before the move the claim is over: a pre-move resume needs a new
    /// unlock, so the computer-login-used mark goes with it — the person is never left without their fallback.
    /// After the move the resume finishes from the files and needs no unlock, so the mark stays as it is.
    fn failed(&self, transient: Transient, step: Step) -> Outcome {
        self.record_transient(&transient, step);
        if step < Step::Moved {
            self.clear_os_login_used();
        }
        Outcome::Transient(transient)
    }
}

fn record_pin_phc(record: &Record) -> Option<&str> {
    record.owner_pin_phc.as_ref().map(|phc| phc.0.as_str())
}

fn new_record() -> Record {
    Record {
        stamp: now_text(),
        ..Record::default()
    }
}

fn now_text() -> String {
    Utc::now().to_rfc3339()
}

/// The legacy owner lock through the process holder (X1); held elsewhere is transient.
fn record_room_failure(failure: Failure) -> Failure {
    match failure {
        Failure::Transient(mut transient) => {
            transient.record_room = true;
            Failure::Transient(transient)
        }
        permanent => permanent,
    }
}

fn record_room_outcome(outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Transient(mut transient) => {
            transient.record_room = true;
            Outcome::Transient(transient)
        }
        outcome => outcome,
    }
}

#[cfg(any(test, feature = "test-support"))]
static FAIL_NEXT_LEGACY_LOCK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn fail_next_legacy_lock_for_test() {
    FAIL_NEXT_LEGACY_LOCK.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn clear_fail_next_legacy_lock_for_test() {
    FAIL_NEXT_LEGACY_LOCK.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn hold_legacy_lock(legacy: &Path) -> Result<OwnerLock, Failure> {
    #[cfg(any(test, feature = "test-support"))]
    if FAIL_NEXT_LEGACY_LOCK.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return Err(Failure::Transient(Transient {
            cause: TransientCause::OwnerLockHeld,
            copy_saved: false,
            record_room: false,
            detail: "injected legacy owner-lock hold".into(),
        }));
    }
    crate::db::hold_owner_lock(legacy).map_err(|error| {
        Failure::Transient(Transient {
            cause: match &error {
                crate::db::DbError::LiveDatabaseInUse(_) => TransientCause::OwnerLockHeld,
                _ => TransientCause::Io,
            },
            copy_saved: false,
            record_room: false,
            detail: match &error {
                crate::db::DbError::LiveDatabaseInUse(_) => {
                    "the legacy file is open elsewhere".into()
                }
                _ => "the legacy file cannot be locked".into(),
            },
        })
    })
}

fn io_cause(error: &std::io::Error) -> TransientCause {
    if files::is_disk_full(error) {
        TransientCause::DiskFull
    } else {
        TransientCause::Io
    }
}

fn io_failure(error: std::io::Error) -> Failure {
    Failure::Transient(Transient {
        cause: io_cause(&error),
        copy_saved: false,
        record_room: false,
        detail: "the device cannot complete the file operation".into(),
    })
}

fn store_failure(error: DeviceStoreError) -> Failure {
    Failure::Transient(store_transient(error, false))
}

fn store_transient(error: DeviceStoreError, copy_saved: bool) -> Transient {
    Transient {
        record_room: false,
        cause: match &error {
            DeviceStoreError::Io(io) if files::is_disk_full(io) => TransientCause::DiskFull,
            _ => TransientCause::Io,
        },
        copy_saved,
        detail: "the device store cannot be used".into(),
    }
}

/// Step 7's second half: the room opens with this build and `quick_check` answers ok.
fn open_check(room_file: &Path) -> Result<(), StepFailure> {
    if let Some(error) = injected(Inject::OpenCheck) {
        return Err(db_failure(
            MovedNotOpenedReason::Open,
            crate::db::DbError::Io(error),
        ));
    }
    let db =
        Database::open(room_file).map_err(|error| db_failure(MovedNotOpenedReason::Open, error))?;
    let answer: String = db
        .conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|error| db_failure(MovedNotOpenedReason::QuickCheck, error.into()))?;
    if answer == "ok" {
        Ok(())
    } else {
        Err(StepFailure::Moved(MovedNotOpenedReason::QuickCheck, answer))
    }
}

/// How a step after the move failed (C3): a passing state of the device (a full disk, an I/O error, the file busy)
/// is transient and tried again; only what the file itself shows is "moved, not opened".
enum StepFailure {
    Passing(TransientCause, String),
    Moved(MovedNotOpenedReason, String),
}

/// A SQLite error that is a passing state of the device, not of the file: its transient cause.
fn sqlite_cause(error: &rusqlite::Error) -> Option<TransientCause> {
    match error {
        rusqlite::Error::SqliteFailure(failure, _) => match failure.code {
            rusqlite::ErrorCode::DiskFull => Some(TransientCause::DiskFull),
            rusqlite::ErrorCode::SystemIoFailure
            | rusqlite::ErrorCode::CannotOpen
            | rusqlite::ErrorCode::OutOfMemory => Some(TransientCause::Io),
            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked => {
                Some(TransientCause::WalReturned)
            }
            _ => None,
        },
        _ => None,
    }
}

/// [`StepFailure`] of a database error at a step after the move (the split `probe::open_failure` makes before it).
fn db_failure(reason: MovedNotOpenedReason, error: crate::db::DbError) -> StepFailure {
    let cause = match &error {
        crate::db::DbError::Io(io) => Some(io_cause(io)),
        crate::db::DbError::Sqlite(sqlite) => sqlite_cause(sqlite),
        crate::db::DbError::InUseElsewhere(_) => Some(TransientCause::WalReturned),
        _ => None,
    };
    match cause {
        Some(cause) => StepFailure::Passing(cause, "the room database cannot be used".into()),
        None => {
            tracing::warn!(?reason, "room open check failed: {error}");
            let detail = match reason {
                MovedNotOpenedReason::Open => "the room database cannot be opened",
                MovedNotOpenedReason::Fixups => "the room database cannot be prepared",
                MovedNotOpenedReason::QuickCheck => "the room database failed its integrity check",
                MovedNotOpenedReason::HashMismatch => {
                    "the room copy does not match the legacy file"
                }
            };
            StepFailure::Moved(reason, detail.into())
        }
    }
}

/// The points a test cuts the claim at, after each durable act (PLAN, rehearsal shape 14). Never in a build that
/// ships: outside tests [`cut`] does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// The probe's copy is in `scratch/` (an observation point).
    ProbeCopied,
    AfterUnlockRecorded,
    AfterZipWritten,
    AfterCopyRecorded,
    AfterRoomDir,
    AfterLink,
    AfterUnlink,
    AfterSafetyFiles,
    AfterMoveRecorded,
    AfterRoomRow,
    AfterHashChecked,
    AfterFixups,
    AfterOpenChecked,
}

/// #527 test hook: park the link-window finish just before its unlink, so a test can observe
/// the session while another account's move is mid-finish — the legacy file still present, the
/// room file already linked. Keyed by the device dir: the test binary's threads run in one
/// process, so a process-wide pause must fire only for the arming test's own install.
#[cfg(any(test, feature = "test-support"))]
type LinkFinishPause = Option<(
    std::path::PathBuf,
    std::sync::Arc<std::sync::Barrier>,
    std::sync::Arc<std::sync::Barrier>,
)>;

#[cfg(any(test, feature = "test-support"))]
pub static LINK_FINISH_PAUSE_FOR_TEST: std::sync::Mutex<LinkFinishPause> =
    std::sync::Mutex::new(None);

/// Reset the park even when the test fails — a parked hook left armed hangs every later claim.
#[cfg(any(test, feature = "test-support"))]
pub struct LinkFinishPauseReset;
#[cfg(any(test, feature = "test-support"))]
impl Drop for LinkFinishPauseReset {
    fn drop(&mut self) {
        *LINK_FINISH_PAUSE_FOR_TEST
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// Where a test makes the disk full (C3): each step's own write, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Inject {
    /// Step 3: the zip.
    Zip,
    /// Step 4: the link.
    Link,
    /// Step 6: this build's open of the room.
    Open,
    /// Step 6: the room file's transaction (made as SQLite's own `SQLITE_FULL`, only in tests).
    #[cfg_attr(not(test), allow(dead_code))]
    Fixups,
    /// Step 6: the durability checkpoint of the room write.
    #[cfg_attr(not(test), allow(dead_code))]
    Checkpoint,
    /// Step 6: the retirement of the untyped legacy credentials.
    #[cfg_attr(not(test), allow(dead_code))]
    Retire,
    /// Step 6: the device store's rows.
    DeviceRows,
    /// Step 7: the open check.
    OpenCheck,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    pub(crate) static INJECT_AT: std::cell::Cell<Option<Inject>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// A test's reused inode (N1): the room file reads as having the legacy file's recorded identity.
    pub(crate) static SAME_ID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A test's read error at the room-is-the-legacy check (M1): one io error, then cleared.
    pub(crate) static ROOM_CHECK_ERR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A test's full disk at `point`, once; nothing outside tests.
#[inline]
pub(crate) fn injected(point: Inject) -> Option<std::io::Error> {
    #[cfg(any(test, feature = "test-support"))]
    if INJECT_AT.with(|at| at.get()) == Some(point) {
        INJECT_AT.with(|at| at.set(None));
        return Some(std::io::Error::from(std::io::ErrorKind::StorageFull));
    }
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = point;
    None
}

/// Counts the completed step-6 checkpoints; a test reads it to prove the finish ran one.
#[cfg(any(test, feature = "test-support"))]
pub static FIXUP_CHECKPOINTS_FOR_TEST: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(feature = "test-support")]
static FAIL_DEVICE_ROWS_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Another crate's host test: the next device-store row write of a finish after the move fails
/// once, as a full disk or a transient store error would. `test-support` never ships in the app.
#[cfg(feature = "test-support")]
pub fn fail_next_device_rows_write_for_test() {
    FAIL_DEVICE_ROWS_FOR_TEST.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// A full disk as SQLite reports it (`SQLITE_FULL`), for [`Inject::Fixups`].
#[cfg(test)]
fn sqlite_full() -> crate::db::DbError {
    crate::db::DbError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL),
        None,
    ))
}

/// A test's observation, run once when the claim reaches its point.
#[cfg(test)]
type Observe = Box<dyn FnOnce()>;

#[cfg(test)]
thread_local! {
    pub(crate) static CUT_AT: std::cell::Cell<Option<Cut>> = const { std::cell::Cell::new(None) };
    pub(crate) static AT_POINT: std::cell::RefCell<Option<(Cut, Observe)>> = const { std::cell::RefCell::new(None) };
}

/// A test's cut: a panic at `point` (as a kill would stop the process there; the locks go with it), or its
/// observation. Nothing outside tests.
#[inline]
pub(crate) fn cut(point: Cut) {
    #[cfg(test)]
    {
        let observe = AT_POINT.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_some_and(|(at, _)| *at == point) {
                slot.take().map(|(_, observe)| observe)
            } else {
                None
            }
        });
        if let Some(observe) = observe {
            observe();
        }
        if CUT_AT.with(|at| at.get()) == Some(point) {
            CUT_AT.with(|at| at.set(None));
            panic!("legacy claim cut at {point:?}");
        }
    }
    #[cfg(not(test))]
    let _ = point;
}

/// The legacy-fixture generator (the BIR_DEVICE_DIR contract point 9), test-support only:
/// an UNLOCKED pre-rooms database — the current schema, as v0.2.0 writes it — with the
/// planted taxpayer profiles and return rows the run-folder rehearsals need.
/// Writes ONLY to a path it creates inside the named run folder: an existing file or a path
/// outside it is refused.
#[cfg(feature = "test-support")]
pub mod fixture {
    use std::path::{Path, PathBuf};

    /// Write the fixture database at `target`, which must not exist and must lie inside
    /// `run_folder` (canonicalized; the run folder itself must exist).
    pub fn write_legacy_fixture(run_folder: &Path, target: &Path) -> Result<(), String> {
        let run_folder = std::fs::canonicalize(run_folder)
            .map_err(|error| format!("the run folder cannot be read: {error}"))?;
        if target.exists() {
            return Err(format!("refusing an existing file: {}", target.display()));
        }
        let parent = target
            .parent()
            .ok_or_else(|| "the target has no folder".to_owned())?;
        let parent = std::fs::canonicalize(parent)
            .map_err(|error| format!("the target's folder cannot be read: {error}"))?;
        if !parent.starts_with(&run_folder) {
            return Err(format!(
                "refusing a path outside the run folder: {}",
                target.display()
            ));
        }
        let mut db = crate::db::Database::open(target).map_err(|error| error.to_string())?;
        for tin_root in ["111111114", "123456788"] {
            db.create_taxpayer(crate::tax_profile::NewTaxpayer {
                tin_root: tin_root.into(),
                name: "Legacy Fixture Taxpayer".into(),
                taxpayer_type: crate::profile::TaxpayerType::Individual,
                birth_date: None,
                head_office: crate::tax_profile::BranchFacts {
                    rdo_code: "039".into(),
                    registered_address: "Quezon City".into(),
                    zip_code: "1100".into(),
                    phone: "09170000000".into(),
                    email: "legacy@example.test".into(),
                },
            })
            .map_err(|error| error.to_string())?;
        }
        db.set_yearly_forms("11111111400000", 2026, &["0619E"])
            .map_err(|error| error.to_string())?;
        db.set_year_facts(
            "11111111400000",
            2026,
            &crate::tax_profile::YearFactsPatch::from_json(&serde_json::json!({
                "line_of_business": "Bookkeeping services",
                "is_government_withholding_entity": false,
                "eopt_tier": "Micro",
            }))
            .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        crate::legacy_claim::fixture::write_one_draft_return(&mut db)?;
        // #551 box 2: the fixture rehearses the upgrade this notice exists for — a 0.2 install
        // whose inbox was connected with Google sign-in, carried into a build that has none.
        let tin = "12345678800000";
        let mut profile = db
            .get_profile(tin)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "the fixture taxpayer has no profile".to_owned())?;
        profile.imap_email = Some("legacy-inbox@example.test".into());
        profile.email_auth_method = crate::profile::EmailAuthMethod::GoogleOAuth;
        db.save_profile(profile)
            .map_err(|error| error.to_string())?;
        db.persist_google_oauth_for_inbox(
            "legacy-inbox@example.test",
            "fixture-access-token",
            "fixture-refresh-token",
            Some(tin),
        )
        .map_err(|error| error.to_string())?;
        crate::legacy_claim::fixture::write_one_queued_draft(&mut db)?;
        Ok(())
    }

    /// The same planted file after the ownership choice an old solo file implies:
    /// `access_mode` and `admin_tin_root` are what today's migration infers for the active taxpayer. The runner uses
    /// this only for a signed-out, already-set-up scratch device; the unadorned legacy fixture keeps its first-boot
    /// claim rehearsal shape.
    pub fn write_solo_fixture(run_folder: &Path, target: &Path) -> Result<(), String> {
        write_legacy_fixture(run_folder, target)?;
        let db = crate::db::Database::open(target).map_err(|error| error.to_string())?;
        db.set_setting("access_mode", "solo")
            .map_err(|error| error.to_string())?;
        db.set_setting("admin_tin_root", "111111114")
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// The same fixture already set up as a solo owner with a local sign-in. The verifier is a
    /// fixture marker, not a PIN: the proof drives only the public TIN cells, never a code.
    pub fn write_locked_legacy_fixture(run_folder: &Path, target: &Path) -> Result<(), String> {
        write_legacy_fixture(run_folder, target)?;
        let db = crate::db::Database::open(target).map_err(|error| error.to_string())?;
        db.set_taxpayer_pin_hash(
            "123456788",
            Some("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA"),
        )
        .map_err(|error| error.to_string())?;
        db.set_setting("admin_tin_root", "123456788")
            .map_err(|error| error.to_string())?;
        db.set_setting("access_mode", "solo")
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// The planted file with a help-desk legacy lock: `1357` is the administrator credential the
    /// legacy unlock accepts, while `123456788`'s taxpayer PIN is `2222`. This is a fixed invented
    /// scratch fixture only; those values are never secrets.
    pub fn write_locked_fixture(run_folder: &Path, target: &Path) -> Result<(), String> {
        write_legacy_fixture(run_folder, target)?;
        let db = crate::db::Database::open(target).map_err(|error| error.to_string())?;
        db.set_setting("access_mode", "helpdesk")
            .map_err(|error| error.to_string())?;
        db.set_setting("app_lock_pin_hash", &crate::crypto::hash_pin("1357"))
            .map_err(|error| error.to_string())?;
        db.set_taxpayer_pin_hash("123456788", Some(&crate::crypto::hash_pin("2222")))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// The locked planted file with one fixed invented recovery key. The key is only a scratch
    /// fixture value, typed by the driven tests into the recovery-key boxes they own.
    pub fn write_locked_recovery_fixture(run_folder: &Path, target: &Path) -> Result<(), String> {
        write_locked_fixture(run_folder, target)?;
        let db = crate::db::Database::open(target).map_err(|error| error.to_string())?;
        db.set_setting(
            "admin_recovery_key_hash",
            &crate::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD"),
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn write_one_draft_return(db: &mut crate::db::Database) -> Result<(), String> {
        let profile = db
            .get_profile("11111111400000")
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "the fixture taxpayer profile is missing".to_owned())?;
        let mut draft =
            crate::forms::form_0619e::Form0619EDraft::new_from_profile(&profile, 2026, 11);
        draft.any_taxes_withheld = true;
        draft.line_of_business = "Bookkeeping services".into();
        draft.item_14_amount_of_remittance = 1.0;
        draft.recompute();
        db.save_queueable_draft(&draft)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn write_one_queued_draft(db: &mut crate::db::Database) -> Result<(), String> {
        #[derive(serde::Serialize)]
        struct Draft {
            fixture: bool,
        }
        db.save_form_draft(
            "12345678800000",
            "0619E",
            2026,
            Some(1),
            &crate::forms::FilingStatus::Draft,
            &Draft { fixture: true },
        )
        .map_err(|error| error.to_string())?;
        // the queue is form_drafts.status; the row is set raw, as the reviewed queue paths
        // leave it, so the fixture never depends on the send paths it rehearses
        db.conn
            .execute_batch(
                "UPDATE form_drafts SET status = 'Queued'
                 WHERE tin = '12345678800000' AND form_code = '0619E';",
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// The fixture's target inside a run folder, for the just recipe's callers.
    pub fn fixture_target(run_folder: &Path) -> PathBuf {
        run_folder.join("bir_data.db")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_fixture_has_both_planted_taxpayers_and_returns() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_legacy_fixture(run.path(), &target).unwrap();
            assert!(target.exists(), "the fixture file exists");
            let db = crate::db::Database::open(&target).unwrap();
            let taxpayers = db.list_taxpayers().unwrap();
            assert_eq!(taxpayers.len(), 2, "both planted taxpayer profiles");
            let drafts = db
                .conn
                .prepare("SELECT status FROM form_drafts WHERE form_code = '0619E' ORDER BY status")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(
                drafts,
                vec!["Draft".to_owned(), "Queued".to_owned()],
                "the valid practice draft and the planted queued row"
            );
            let draft: crate::forms::form_0619e::Form0619EDraft = db
                .get_form_draft("11111111400000", "0619E", 2026, Some(11))
                .unwrap()
                .unwrap();
            let errors = crate::forms::FormValidator::validate(&draft);
            assert_eq!(errors, Vec::<(String, String)>::new());
        }

        #[test]
        fn the_locked_fixture_carries_the_fixed_legacy_admin_and_client_pins() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_locked_fixture(run.path(), &target).unwrap();
            let db = crate::db::Database::open(&target).unwrap();
            assert_eq!(
                db.get_setting("access_mode").unwrap().as_deref(),
                Some("helpdesk")
            );
            assert_eq!(
                db.get_setting("app_lock_pin_hash").unwrap().as_deref(),
                Some(crate::crypto::hash_pin("1357").as_str())
            );
            let pin_hash: Option<String> = db
                .conn
                .query_row(
                    "SELECT pin_hash FROM taxpayers WHERE tin_root = '123456788'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                pin_hash.as_deref(),
                Some(crate::crypto::hash_pin("2222").as_str())
            );
            assert_eq!(db.get_setting("admin_recovery_key_hash").unwrap(), None);
        }

        #[test]
        fn the_locked_recovery_fixture_carries_the_fixed_legacy_recovery_key() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_locked_recovery_fixture(run.path(), &target).unwrap();
            let db = crate::db::Database::open(&target).unwrap();
            assert_eq!(
                db.get_setting("access_mode").unwrap().as_deref(),
                Some("helpdesk")
            );
            assert_eq!(
                db.get_setting("app_lock_pin_hash").unwrap().as_deref(),
                Some(crate::crypto::hash_pin("1357").as_str())
            );
            assert_eq!(
                db.get_setting("admin_recovery_key_hash")
                    .unwrap()
                    .as_deref(),
                Some(crate::crypto::hash_recovery_key("AAAA-BBBB-CCCC-DDDD").as_str())
            );
        }

        #[test]
        fn the_solo_fixture_carries_the_inferred_owner_choice() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_solo_fixture(run.path(), &target).unwrap();
            let db = crate::db::Database::open(&target).unwrap();
            assert_eq!(
                db.get_setting("access_mode").unwrap().as_deref(),
                Some("solo")
            );
            assert_eq!(
                db.get_setting("admin_tin_root").unwrap().as_deref(),
                Some("111111114")
            );
            let drafts = db
                .conn
                .prepare("SELECT status FROM form_drafts WHERE form_code = '0619E' ORDER BY status")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(
                drafts,
                vec!["Draft".to_owned(), "Queued".to_owned()],
                "the solo fixture keeps both planted returns"
            );
        }

        #[test]
        fn the_locked_fixture_is_a_solo_owner_behind_a_local_sign_in() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_locked_legacy_fixture(run.path(), &target).unwrap();
            let db = crate::db::Database::open(&target).unwrap();
            assert_eq!(
                db.get_setting("access_mode").unwrap().as_deref(),
                Some("solo")
            );
            assert_eq!(
                db.get_setting("admin_tin_root").unwrap().as_deref(),
                Some("123456788")
            );
            let pin_hash: Option<String> = db
                .conn
                .query_row(
                    "SELECT pin_hash FROM taxpayers WHERE tin_root = '123456788'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(
                pin_hash
                    .as_deref()
                    .is_some_and(|hash| hash.starts_with("$argon2id$"))
            );
        }

        #[test]
        fn the_fixture_inbox_is_connected_to_google_as_in_zero_two() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_legacy_fixture(run.path(), &target).unwrap();
            let db = crate::db::Database::open(&target).unwrap();
            let profile = db.get_profile("12345678800000").unwrap().unwrap();
            assert_eq!(
                profile.email_auth_method,
                crate::profile::EmailAuthMethod::GoogleOAuth,
                "the 0.2 fixture's inbox is on Google sign-in"
            );
            let rows: i64 = db
                .conn
                .query_row("SELECT COUNT(*) FROM inbox_oauth_tokens", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(rows, 1, "one persisted Google grant");
        }

        #[test]
        fn the_generator_refuses_an_existing_file() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            std::fs::write(&target, "occupied").unwrap();
            let error =
                write_legacy_fixture(run.path(), &target).expect_err("an existing file is refused");
            assert!(error.contains("existing file"), "{error}");
            // and the file is UNTOUCHED
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "occupied");
        }

        #[test]
        fn the_generator_refuses_a_path_outside_the_run_folder() {
            let run = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            let target = outside.path().join("bir_data.db");
            let error = write_legacy_fixture(run.path(), &target)
                .expect_err("a path outside the run folder is refused");
            assert!(error.contains("outside the run folder"), "{error}");
            assert!(!target.exists(), "nothing was written outside");
        }

        #[test]
        fn the_first_sign_in_claims_the_fixture_as_a_legacy_install() {
            let run = tempfile::tempdir().unwrap();
            let target = fixture_target(run.path());
            write_legacy_fixture(run.path(), &target).unwrap();
            // the claim probe reads the fixture the way a first sign-in does: a legacy
            // database in place, claimable as a pre-rooms install
            let layout = crate::rooms::Layout::at(run.path());
            let probe = crate::legacy_claim::LegacyClaim::at(layout);
            assert!(
                probe.is_ok(),
                "the first sign-in claims its file as a legacy install: {:?}",
                probe.err()
            );
        }
    }
}
