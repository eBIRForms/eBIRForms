//! The shipped app 1.0.1's TIN-list row-parse rules, frozen, against the
//! server's answers: CI catches any server change that breaks the TIN list
//! in installs of that app.
//!
//! Everything under `frozen` is v1.0.1's row-parse logic: frozen, never
//! edited; newer shipped versions go alongside. It is copied from
//! `git show v1.0.1:crates/bir-submit/src/tins.rs` (annotated tag object
//! `24d6669edda2c7aa07339add95c7fbdbda8a23d9`, commit
//! `14742fe594afd4e0435f4de9e70d57a000767855`: the row parse, and the
//! `TinKey` of `src/wire.rs` it keys rows by) as plain functions and
//! types. The frozen copy pins the release account site itself (there is
//! no `BUWIZ_ACCOUNT_URL` override) and drops `#[non_exhaustive]`.

use serde_json::Value;

mod frozen {
    use serde_json::Value;

    /// v1.0.1 `crates/bir-submit/src/wire.rs`: the one key two TINs are
    /// compared by, the 9-digit root and the 5-digit branch.
    #[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub struct TinKey {
        pub root: String,
        pub branch: String,
    }

    impl TinKey {
        pub fn parse(tin: &str) -> Option<Self> {
            let digits: String = tin.chars().filter(char::is_ascii_digit).collect();
            let branch = match digits.len() {
                9 => "00000".to_owned(),
                12 => format!("00{}", &digits[9..]),
                14 => digits[9..].to_owned(),
                _ => return None,
            };
            Some(Self {
                root: digits[..9].to_owned(),
                branch,
            })
        }
    }

    impl std::fmt::Debug for TinKey {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "TinKey(***-***-***-{})", self.branch)
        }
    }

    /// v1.0.1: the account site a release build pins a row's link to.
    pub const ACCOUNT_SITE: &str = "https://account.buwiz.com";

    /// v1.0.1 `pinned_account_url`, with the release build's pinned site.
    pub fn pinned_account_url(url: &str) -> Option<String> {
        let site = url::Url::parse(ACCOUNT_SITE).expect("the account site is a URL");
        let page = url::Url::parse(url.trim()).ok()?;
        (page.scheme() == site.scheme()
            && page.host_str().is_some()
            && page.host_str() == site.host_str()
            && page.username().is_empty()
            && page.password().is_none()
            && page.port() == site.port())
        .then(|| page.to_string())
    }

    /// v1.0.1 `TinStatus`: a row's state on the account. An unknown value
    /// is kept as `Other` and never blocks anything.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum TinStatus {
        Approved,
        Unverified,
        Pending,
        NeedsFix,
        Paused,
        TestOnly,
        Other(String),
    }

    impl TinStatus {
        /// A missing `status` is `approved` (servers before the state list).
        pub fn parse(status: Option<&str>) -> Self {
            match status {
                None | Some("approved") => TinStatus::Approved,
                Some("unverified") => TinStatus::Unverified,
                Some("pending") => TinStatus::Pending,
                Some("needs_fix") => TinStatus::NeedsFix,
                Some("paused") => TinStatus::Paused,
                Some("test_only") => TinStatus::TestOnly,
                Some(other) => TinStatus::Other(other.to_owned()),
            }
        }
    }

    /// v1.0.1 `Next`: what the app does next with a row.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Next {
        Send,
        Wait,
        Fix,
    }

    impl Next {
        /// The row's `next`. A row without one (a server from before it),
        /// or with a word this app does not know, falls back: `can_send` is
        /// Send, an `action` is Fix, anything else Wait.
        pub fn parse(next: Option<&str>, can_send: bool, has_action: bool) -> Self {
            match next {
                Some("send") => Next::Send,
                Some("wait") => Next::Wait,
                Some("fix") => Next::Fix,
                _ if can_send => Next::Send,
                _ if has_action => Next::Fix,
                _ => Next::Wait,
            }
        }
    }

    /// v1.0.1 `AccountTin`: one TIN on the account.
    #[derive(Clone, PartialEq, Eq)]
    pub struct AccountTin {
        pub key: TinKey,
        pub registered_name: String,
        pub status: TinStatus,
        pub can_send: bool,
        pub next: Next,
        pub message: Option<String>,
        pub test_only: bool,
        pub reasons: Vec<String>,
        pub note: Option<String>,
        pub action_url: Option<String>,
    }

    impl AccountTin {
        pub fn parse(row: &Value) -> Option<Self> {
            let key = TinKey::parse(row["tin"].as_str()?)?;
            let status = TinStatus::parse(row["status"].as_str());
            let text = |value: &Value| {
                value
                    .as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            };
            let can_send = row["can_send"]
                .as_bool()
                .unwrap_or(status == TinStatus::Approved);
            Some(Self {
                key,
                registered_name: text(&row["registered_name"]).unwrap_or_default(),
                can_send,
                next: Next::parse(row["next"].as_str(), can_send, !row["action"].is_null()),
                message: text(&row["message"]),
                test_only: row["test_only"]
                    .as_bool()
                    .unwrap_or(status == TinStatus::TestOnly),
                status,
                reasons: row["reasons"]
                    .as_array()
                    .map(|reasons| reasons.iter().filter_map(text).collect())
                    .unwrap_or_default(),
                note: text(&row["note"]),
                action_url: text(&row["action"]["url"]).and_then(|url| pinned_account_url(&url)),
            })
        }
    }

    impl std::fmt::Debug for AccountTin {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("AccountTin")
                .field("key", &self.key)
                .field("status", &self.status)
                .field("can_send", &self.can_send)
                .field("next", &self.next)
                .field("test_only", &self.test_only)
                .field("reasons", &self.reasons.len())
                .field("note", &self.note.is_some())
                .field("action_url", &self.action_url.is_some())
                .finish_non_exhaustive()
        }
    }

    /// v1.0.1 `AccountTins`: the account's list as one read saw it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct AccountTins {
        pub rows: Vec<AccountTin>,
        pub complete: bool,
        pub fetched_at: i64,
        pub stale: bool,
    }

    impl AccountTins {
        /// A `/api/tax-profiles` answer read at `fetched_at`. A row whose
        /// `tin` is not 9, 12 or 14 digits is left out, and then the list
        /// is not complete. It is complete only when `include` is exactly
        /// `"all"` and `profiles` is a list whose every row was read.
        pub fn parse(body: &Value, fetched_at: i64) -> Self {
            let profiles = body["profiles"].as_array();
            let rows: Vec<AccountTin> = profiles
                .map(|profiles| profiles.iter().filter_map(AccountTin::parse).collect())
                .unwrap_or_default();
            let complete = body["include"].as_str() == Some("all")
                && profiles.is_some_and(|profiles| profiles.len() == rows.len());
            Self {
                rows,
                complete,
                fetched_at,
                stale: false,
            }
        }

        /// The row for `key`: of two rows for one TIN, the one that can
        /// send, else the first.
        pub fn find(&self, key: &TinKey) -> Option<&AccountTin> {
            let mut rows = self.rows.iter().filter(|row| &row.key == key);
            rows.clone()
                .find(|row| row.can_send)
                .or_else(|| rows.next())
        }
    }
}

use frozen::{Next, TinKey, TinStatus};

/// The chip the shipped app shows a row, in the app's words: the TIN is
/// activated and sends, the owner acts on the account site (verify or
/// fix), or the row waits on Buwiz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chip {
    Activated,
    Act,
    Wait,
}

fn chip(row: &frozen::AccountTin) -> Chip {
    match row.next {
        Next::Send => Chip::Activated,
        Next::Fix => Chip::Act,
        Next::Wait => Chip::Wait,
    }
}

fn parse_fixture(bytes: &str) -> frozen::AccountTins {
    let body: Value = serde_json::from_str(bytes).expect("the fixture is JSON");
    frozen::AccountTins::parse(&body, 1_767_225_600)
}

const GOLDEN: &str = include_str!("fixtures/tax_profiles_all.json");
const SERVER_001496EFE: &str = include_str!("fixtures/server_include_all_001496efe.json");
const SERVER_CURRENT: &str = include_str!("fixtures/server_include_all_a835b574.json");

fn row_for<'a>(list: &'a frozen::AccountTins, tin: &str) -> &'a frozen::AccountTin {
    list.find(&TinKey::parse(tin).unwrap())
        .unwrap_or_else(|| panic!("{tin} listed"))
}

const TEST_TIN_MESSAGE: &str = "A test TIN: a send for it ends as a dry run, with a signed receipt. Buwiz never sends it to the BIR.";

fn reserved_test_root(root: &str) -> bool {
    root == "000000000" || root == "111111114"
}

#[test]
fn every_row_of_the_server_current_answer_parses() {
    let list = parse_fixture(SERVER_CURRENT);
    assert_eq!(list.rows.len(), 12, "every row of the fixture parses");
    assert!(
        list.complete,
        "no row was dropped, so the list stays complete"
    );
    for row in &list.rows {
        assert!(
            matches!(
                row.key.root.as_str(),
                "000000000" | "111111114" | "123456789" | "000222001"
            ),
            "only reserved test roots or labelled server-test roots are used"
        );
        assert!(!row.registered_name.is_empty(), "{} named", row.key.root);
        assert!(row.message.is_some(), "{} messaged", row.key.root);
    }
}

#[test]
fn reserved_test_root_rows_have_the_real_test_shape() {
    let list = parse_fixture(SERVER_CURRENT);
    let test_rows: Vec<_> = list
        .rows
        .iter()
        .filter(|row| reserved_test_root(&row.key.root))
        .collect();
    assert_eq!(test_rows.len(), 5, "the five state rows on reserved roots");
    for row in test_rows {
        assert!(row.test_only, "{} marked test-only", row.key.root);
        if row.can_send {
            assert_eq!(row.message.as_deref(), Some(TEST_TIN_MESSAGE));
        }
    }

    let body: Value = serde_json::from_str(SERVER_CURRENT).expect("the fixture is JSON");
    for row in body["profiles"].as_array().unwrap() {
        let digits: String = row["tin"]
            .as_str()
            .unwrap()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        if reserved_test_root(&digits[..9]) {
            assert_eq!(row["test_only"], true, "{} test-only", row["tin"]);
            assert!(
                row.get("confirmation_email").is_none(),
                "the server never sends a test root's confirmation address"
            );
            assert!(
                row.get("copy").is_none(),
                "the server never sends a test root's copy state"
            );
        } else {
            assert!(
                row.get("test_only").is_none(),
                "{} is not test-only",
                row["tin"]
            );
        }
    }
}

#[test]
fn the_fixture_covers_todays_full_scope_shapes() {
    let body: Value = serde_json::from_str(SERVER_CURRENT).expect("the fixture is JSON");
    let rows = body["profiles"].as_array().unwrap();
    assert_eq!(rows.len(), 12);
    for status in ["approved", "paused", "unverified", "pending", "needs_fix"] {
        assert!(
            rows.iter().any(|row| row["status"] == status),
            "a {status} row"
        );
    }
    assert_eq!(
        rows.iter()
            .filter(|row| row.get("confirmation_email").is_some())
            .count(),
        5,
        "the four own full-scope rows and the file-grant row carry the address"
    );
    let mut copy_states: Vec<&str> = rows
        .iter()
        .filter_map(|row| row["copy"]["state"].as_str())
        .collect();
    copy_states.sort_unstable();
    assert_eq!(copy_states, ["off", "off", "on", "waiting"]);
    for row in rows {
        assert!(
            row["details"]["registered_name"].is_string(),
            "{} details carry the row's registered name",
            row["tin"]
        );
        assert!(
            row["details_version"].is_u64(),
            "{} details version",
            row["tin"]
        );
        assert!(
            row["details_updated_at"].is_number() || row["details_updated_at"].is_null(),
            "{} details write time",
            row["tin"]
        );
    }
    let waiting = rows
        .iter()
        .find(|row| row["copy"]["state"] == "waiting")
        .expect("a waiting copy row");
    assert_eq!(waiting["copy"]["hint"], "n***@example.com");
    assert_eq!(waiting["copy"]["current_hint"], "i***@example.com");
    assert!(waiting["copy"]["effective_at"].is_number());

    let before_ask = rows
        .iter()
        .find(|row| row["tin"] == "000-222-001-00000")
        .expect("a pre-ask owned-elsewhere row");
    assert_eq!(before_ask["owned_elsewhere"], true);
    assert_eq!(before_ask["access_request"], Value::Null);
    assert_eq!(before_ask["shared"], Value::Null);
    assert!(before_ask.get("owner_email").is_none());

    let open = rows
        .iter()
        .find(|row| row["tin"] == "000-222-001-00001")
        .expect("an open access-request row");
    assert_eq!(open["owned_elsewhere"], true);
    assert_eq!(open["access_request"]["state"], "open");
    assert!(open["access_request"]["asked_at"].is_number());
    assert_eq!(open["access_request"]["answered_at"], Value::Null);
    assert_eq!(open["shared"], Value::Null);

    let shared = rows
        .iter()
        .find(|row| row["tin"] == "000-222-001-00002")
        .expect("a shared row");
    assert_eq!(shared["owned_elsewhere"], true);
    assert_eq!(shared["access_request"]["state"], "file");
    assert_eq!(shared["shared"]["role"], "file");
    assert_eq!(shared["confirmation_email"], "000222001@buwiz.com");
    assert!(shared.get("copy").is_none(), "a shared row has no copy");

    for row in rows.iter().filter(|row| {
        row["tin"]
            .as_str()
            .is_some_and(|tin| tin.starts_with("123-456-789-") || tin.starts_with("000-222-001-"))
    }) {
        assert!(
            row["registered_name"]
                .as_str()
                .unwrap()
                .contains("SYNTHETIC"),
            "{} labelled synthetic",
            row["tin"]
        );
    }
}

#[test]
fn status_next_and_can_send_come_out_as_1_0_1_acts_on_them() {
    let list = parse_fixture(SERVER_CURRENT);
    let cases = [
        (
            "000-000-000-00000",
            TinStatus::Approved,
            true,
            Chip::Activated,
        ),
        (
            "123-456-789-00000",
            TinStatus::Approved,
            true,
            Chip::Activated,
        ),
        (
            "123-456-789-00001",
            TinStatus::Approved,
            true,
            Chip::Activated,
        ),
        (
            "123-456-789-00002",
            TinStatus::Approved,
            true,
            Chip::Activated,
        ),
        (
            "000-222-001-00002",
            TinStatus::Approved,
            true,
            Chip::Activated,
        ),
        ("111-111-114-00000", TinStatus::Paused, false, Chip::Wait),
        ("000-000-000-00003", TinStatus::Unverified, false, Chip::Act),
        ("000-000-000-00004", TinStatus::Pending, false, Chip::Wait),
        ("111-111-114-00001", TinStatus::NeedsFix, false, Chip::Act),
        ("000-222-001-00000", TinStatus::Unverified, false, Chip::Act),
        ("000-222-001-00001", TinStatus::Unverified, false, Chip::Act),
    ];
    for (tin, status, can_send, chip_expected) in cases {
        let row = row_for(&list, tin);
        assert_eq!(&row.status, &status, "{tin} status");
        assert_eq!(row.can_send, can_send, "{tin} can_send");
        assert_eq!(chip(row), chip_expected, "{tin} next/chip");
    }

    let unverified = row_for(&list, "000-000-000-00003");
    assert!(
        unverified
            .action_url
            .as_deref()
            .is_some_and(|url| url.ends_with("/verify")),
        "the unverified row keeps its verify link"
    );
    let needs_fix = row_for(&list, "111-111-114-00001");
    assert_eq!(needs_fix.reasons, ["A photo is too blurry to read."]);
    assert_eq!(needs_fix.note.as_deref(), Some("Retake it in daylight."));
    assert!(
        needs_fix
            .action_url
            .as_deref()
            .is_some_and(|url| url.ends_with("/fix")),
        "the needs_fix row keeps its fix link"
    );
}

#[test]
fn unknown_extra_keys_are_ignored() {
    // The server's current answer already carries keys 1.0.1 never knew
    // (`owned_elsewhere`, `access_request`, `shared`, `permissions`,
    // `tin_masked`, `activated_at`, `reason_codes`, `confirmation_email`
    // and `copy`): the parse above read every row regardless. A key nobody
    // has met yet is no different.
    let body: Value = serde_json::from_str(SERVER_CURRENT).unwrap();
    let mut mutated = body.clone();
    for row in mutated["profiles"].as_array_mut().unwrap() {
        row["a_key_no_shipped_app_knows"] = serde_json::json!({"nested": [1, 2, 3]});
    }
    assert_eq!(
        frozen::AccountTins::parse(&mutated, 1_767_225_600),
        frozen::AccountTins::parse(&body, 1_767_225_600)
    );
}

#[test]
fn branch_detail_blanks_are_ignored_by_the_shipped_parse() {
    let body: Value = serde_json::from_str(SERVER_CURRENT).unwrap();
    let row_json = body["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["tin"] == "123-456-789-00003")
        .expect("the branch blank-details row");
    assert_eq!(
        row_json["details"]["registered_name"],
        "SYNTHETIC NON-TEST BRANCH BLANK DETAILS"
    );
    assert_eq!(row_json["details"]["email"], "");
    assert_eq!(row_json["details"]["phone"], "");
    assert_eq!(
        row_json["details"]["registered_address"],
        "Synthetic branch address"
    );

    let list = parse_fixture(SERVER_CURRENT);
    assert!(list.complete, "the details object drops no row");
    let row = row_for(&list, "123-456-789-00003");
    assert_eq!(
        row.registered_name,
        "SYNTHETIC NON-TEST BRANCH BLANK DETAILS"
    );
    assert_eq!(row.status, TinStatus::Approved);
    assert!(row.can_send);
    assert_eq!(chip(row), Chip::Activated);
    assert_eq!(
        row.message.as_deref(),
        Some("Active. You can send returns for this TIN.")
    );
    assert!(row.action_url.is_none());

    let mut stripped = body.clone();
    let stripped_row = stripped["profiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["tin"] == "123-456-789-00003")
        .unwrap();
    let object = stripped_row.as_object_mut().unwrap();
    object.remove("details");
    object.remove("details_version");
    object.remove("details_updated_at");
    assert_eq!(
        frozen::AccountTins::parse(&stripped, 1_767_225_600),
        frozen::AccountTins::parse(&body, 1_767_225_600),
        "1.0.1 reads the same account fields whether the branch details are there or not"
    );
}

#[test]
fn full_scope_fields_the_frozen_parser_never_knew_are_ignored() {
    let body: Value = serde_json::from_str(SERVER_CURRENT).unwrap();
    let mut stripped = body.clone();
    for row in stripped["profiles"].as_array_mut().unwrap() {
        let object = row.as_object_mut().unwrap();
        for key in [
            "id",
            "tin_masked",
            "activated_at",
            "permissions",
            "owned_elsewhere",
            "access_request",
            "shared",
            "confirmation_email",
            "copy",
            "reason_codes",
            "details",
            "details_version",
            "details_updated_at",
        ] {
            object.remove(key);
        }
    }
    assert_eq!(
        frozen::AccountTins::parse(&stripped, 1_767_225_600),
        frozen::AccountTins::parse(&body, 1_767_225_600)
    );
}

#[test]
fn both_fixtures_give_the_same_chips_for_the_rows_they_share() {
    let golden = parse_fixture(GOLDEN);
    let server = parse_fixture(SERVER_001496EFE);
    assert!(!golden.rows.is_empty());
    for row in &golden.rows {
        let shared = server
            .find(&row.key)
            .unwrap_or_else(|| panic!("the server's answer keeps {}", row.key.root));
        assert_eq!(
            (
                chip(row),
                &row.status,
                row.can_send,
                &row.message,
                &row.action_url
            ),
            (
                chip(shared),
                &shared.status,
                shared.can_send,
                &shared.message,
                &shared.action_url
            ),
            "{} chips alike in both",
            row.key.root
        );
    }
}

#[test]
fn the_parse_rules_themselves_are_the_shipped_ones() {
    // The can_send/action fallback: a row with no `next` sends when it
    // can_send, fixes when it has an action, else waits.
    assert_eq!(Next::parse(None, true, false), Next::Send);
    assert_eq!(Next::parse(None, false, true), Next::Fix);
    assert_eq!(Next::parse(None, false, false), Next::Wait);
    assert_eq!(
        Next::parse(Some("a word 1.0.1 never met"), true, false),
        Next::Send
    );
    // A missing status is approved; an unknown one is kept as Other.
    assert_eq!(TinStatus::parse(None), TinStatus::Approved);
    assert_eq!(
        TinStatus::parse(Some("shipped_after_1_0_1")),
        TinStatus::Other("shipped_after_1_0_1".to_owned())
    );
    // An unreadable TIN drops its row, and then the list is not complete.
    let mut body: Value = serde_json::from_str(SERVER_CURRENT).unwrap();
    body["profiles"][0]["tin"] = serde_json::json!("not a tin");
    let dropped = frozen::AccountTins::parse(&body, 1_767_225_600);
    assert_eq!(dropped.rows.len(), 11);
    assert!(!dropped.complete);
    // Root and branch match as one key: the 9-digit root finds the
    // 14-digit row, and of two rows for one TIN the one that can send wins.
    let list = parse_fixture(SERVER_CURRENT);
    assert!(list.find(&TinKey::parse("000000000").unwrap()).is_some());
    assert!(
        list.find(&TinKey::parse("000-000-000-00000").unwrap())
            .is_some()
    );
    assert!(list.find(&TinKey::parse("000000001").unwrap()).is_none());
    let mut two: Value = serde_json::json!({"include": "all", "profiles": [
        {"tin": "000-000-000-00000", "status": "paused", "can_send": false},
        {"tin": "00000000000000", "status": "approved", "can_send": true}
    ]});
    let pair = frozen::AccountTins::parse(&two, 0);
    let found = pair.find(&TinKey::parse("000000000").unwrap()).unwrap();
    assert!(found.can_send, "the row that can send wins over the first");
    two["profiles"].as_array_mut().unwrap().reverse();
    let reversed = frozen::AccountTins::parse(&two, 0);
    assert!(
        reversed
            .find(&TinKey::parse("000000000").unwrap())
            .unwrap()
            .can_send
    );
}
