//! Home, Calendar and Filings feeds for the redesigned shell: deadlines for
//! the forms each branch files, and the saved and filed returns across every
//! taxpayer. Read-only; nothing here writes.
//!
//! Deadlines come from `calendar_rules::DeadlineResolver::deadlines_for_forms`
//! over each branch's yearly forms (the per-year Forms Set), with the user's
//! deadline overrides applied, exactly as the painted dashboard resolves them.
//!
//! As-needed returns (decision D8c, 2026-10-18) have no period deadline. A
//! saved one that holds its trigger date (a removal, a withholding, a
//! transaction) is a dated row too, due per its form's rule
//! (`calendar_rules::EVENT_DUE_RULES`); the as-needed forms a branch files
//! in a year, with their saved returns that hold no date yet, are listed by
//! `as_needed_forms` for Home's "As needed" list.

use bir_core::calendar_rules::{
    BusinessDayCalendar, DeadlineOverride, DeadlinePeriod, DeadlineResolver, event_due_rule,
};
use bir_core::db::Database;
use bir_core::forms::{FilingStatus, FormDraftSummary};
use chrono::NaiveDate;
use gpui_shell::{HostError, HostModule, HostResult};
use serde_json::{Value, json};

use crate::bir_module::{serialize, with_reader};

/// TypeScript appended to the `bir` module's declarations.
pub const DECLARATIONS: &str = r#"
export interface DeadlineRow {
    tin: string;
    tin_root: string;
    branch_code: string;
    branch_name: string;
    taxpayer_name: string;
    branch_count: number;
    form_code: string;
    form_name: string;
    frequency: "Monthly" | "Quarterly" | "Annual" | "As needed";
    taxable_year: number;
    /** Month 1-12, quarter 1-4, 0 for an annual return, or an as-needed return's stored period. */
    period: number;
    period_label: string;
    due_date: string;
    /** "Not started" | "Draft" | "Queued" | "Submitted" | "Confirmed" | "Paid" */
    status: string;
    /** A Submitted return whose send was only simulated (a dry run, `send.stage` "test_sent"): nothing reached BIR. */
    submitted_dry_run: boolean;
    draft_id: number | null;
    /** The saved return's stored key (`screen_form_open`'s `key`), null when none is saved. */
    return_key: number | null;
}
export function deadlines_between(from: string, to: string): DeadlineRow[];
export interface AsNeededReturn {
    draft_id: number;
    period: number;
    return_key: number | null;
    status: string;
    /** A Submitted return whose send was only simulated (a dry run): nothing reached BIR. */
    submitted_dry_run: boolean;
    updated_at: string;
}
export interface AsNeededForm {
    tin: string;
    tin_root: string;
    branch_code: string;
    branch_name: string;
    taxpayer_name: string;
    branch_count: number;
    form_code: string;
    form_name: string;
    taxable_year: number;
    /** What dates a return ("Removal"), null when the form has no trigger-date rule. */
    trigger: string | null;
    /** When it is due, as the form's guide says. */
    due_rule: string;
    /** Saved returns of the form that hold no trigger date yet. */
    undated: AsNeededReturn[];
}
export function as_needed_forms(year: number): AsNeededForm[];
export interface ReturnRow {
    id: number;
    tin: string;
    tin_root: string;
    branch_code: string;
    branch_name: string;
    taxpayer_name: string;
    branch_count: number;
    form_code: string;
    taxable_year: number;
    period: number;
    period_label: string;
    status: string;
    updated_at: string;
    /** The return's stored key (`screen_form_open`'s `key`): opens exactly this return. */
    return_key: number | null;
    /** The worker sent it to the local mock relay, not to BIR (stored at submission; false for drafts and real sends). */
    submitted_via_relay: boolean;
    /** The worker sent it feed-path through a file grant: its BIR confirmation goes to the TIN owner's Buwiz account, never this account's feed. */
    confirmation_owner_only: boolean;
    /** What the screens say about its send (refused, held, waiting, needs attention ...); null where they keep the status alone. */
    send: SendState | null;
    /** The account-server confirmation matched to this return, including one whose BIR time is missing; null when none matches. */
    account_confirmation: AccountConfirmationRow | null;
}
/** What a screen says about a return's send (bir-app-api `send_state.rs`). */
export interface SendState {
    stage: "queued" | "sending" | "checking" | "waiting" | "held" | "needs_attention" | "refused" | "sent" | "test_sent" | "receipt_unverified";
    /** The sentence the person reads. */
    line: string;
    /** The code a refusal's reason ended in (`tin_not_active`), else null. */
    code: string | null;
    /** When the worker tries again (held and waiting; an RFC 3339 time), else null. */
    next_try_at: string | null;
    /** The person may say whether the BIR's email came (`resolve_unknown_send`). */
    can_resolve: boolean;
}
export function list_returns(which: "filed" | "saved" | "all"): ReturnRow[];
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("deadlines_between", deadlines_between)
        .function("as_needed_forms", as_needed_forms)
        .function("list_returns", list_returns)
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn period_label(period: &DeadlinePeriod) -> (u8, String) {
    match period {
        DeadlinePeriod::Monthly {
            taxable_year,
            month,
        } => (
            *month,
            format!(
                "{} {taxable_year}",
                MONTHS[(*month as usize).clamp(1, 12) - 1]
            ),
        ),
        DeadlinePeriod::Quarterly {
            taxable_year,
            quarter,
        } => (*quarter, format!("Q{quarter} {taxable_year}")),
        DeadlinePeriod::Annual { taxable_year } => (0, format!("TY {taxable_year}")),
        DeadlinePeriod::EventBased => (0, "As needed".to_string()),
    }
}

fn summary_period(summary: &FormDraftSummary) -> u8 {
    summary.month.or(summary.quarter).unwrap_or(0)
}

fn summary_label(summary: &FormDraftSummary) -> String {
    match (summary.month, summary.quarter) {
        (Some(month), _) if (1..=12).contains(&month) => {
            format!("{} {}", MONTHS[month as usize - 1], summary.taxable_year)
        }
        (_, Some(quarter)) if (1..=4).contains(&quarter) => {
            format!("Q{quarter} {}", summary.taxable_year)
        }
        _ => format!("TY {}", summary.taxable_year),
    }
}

fn status_name(status: &FilingStatus) -> String {
    format!("{status:?}")
}

fn parse_date(text: &str) -> Result<NaiveDate, HostError> {
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| HostError::new(format!("dates are YYYY-MM-DD, got {text:?}")))
}

fn error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

/// One branch of one taxpayer, flattened for the feeds.
struct BranchRef {
    tin: String,
    tin_root: String,
    branch_code: String,
    branch_name: String,
    taxpayer_name: String,
    branch_count: usize,
}

fn branches(db: &Database) -> Result<Vec<BranchRef>, HostError> {
    let mut out = Vec::new();
    for taxpayer in db.list_taxpayers().map_err(error)? {
        let count = taxpayer.branches.len();
        for branch in &taxpayer.branches {
            out.push(BranchRef {
                tin: branch.tin.clone(),
                tin_root: taxpayer.taxpayer.tin_root.clone(),
                branch_code: branch.branch_code.clone(),
                branch_name: branch.name.clone(),
                taxpayer_name: taxpayer.taxpayer.name.clone(),
                branch_count: count,
            });
        }
    }
    Ok(out)
}

fn branch_fields(branch: &BranchRef) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    map.insert("tin".into(), json!(branch.tin));
    map.insert("tin_root".into(), json!(branch.tin_root));
    map.insert("branch_code".into(), json!(branch.branch_code));
    map.insert("branch_name".into(), json!(branch.branch_name));
    map.insert("taxpayer_name".into(), json!(branch.taxpayer_name));
    map.insert("branch_count".into(), json!(branch.branch_count));
    map
}

/// Every dated deadline in `[from, to]` for the forms each branch files in
/// the taxable years that can fall in that window, with the return's status.
fn deadline_rows(db: &Database, from: NaiveDate, to: NaiveDate) -> Result<Vec<Value>, HostError> {
    use chrono::Datelike;
    let global = db.get_deadline_overrides();
    let working = bir_core::official_holidays::business_day_calendar();
    // An annual return for year Y is due in Y+1, so the window's first year
    // minus one is the earliest taxable year that can have a deadline in it.
    let first_year = from.year() - 1;
    let last_year = to.year();
    let mut rows = Vec::new();
    for branch in branches(db)? {
        // The profile's own deadline overrides apply on top of the stored
        // global ones, as the Google Calendar sync and the desktop
        // dashboard apply them. A profile that cannot be read costs that
        // branch its profile overrides only, never the other branches' rows.
        let profile = match db.get_profile(&branch.tin) {
            Ok(profile) => profile,
            Err(read_error) => {
                tracing::warn!(
                    tin = %bir_core::logging::tin_for_log(&branch.tin),
                    error = %read_error,
                    "deadline feed: profile unreadable; its own deadline overrides are skipped"
                );
                None
            }
        };
        // The as-needed rows' overrides: global, then the profile's for
        // every Forms Set year (one definition with the Google Calendar
        // sync and the penalty clock, decision P5-9).
        let event_overrides = match &profile {
            Some(profile) => bir_core::forms::event_trigger::as_needed_overrides(&global, profile),
            None => global.clone(),
        };
        // As-needed returns of any taxable year whose due date falls in the
        // window (an estate's year-later deadline, a return filed under
        // another year).
        rows.extend(as_needed_rows(
            db,
            &branch,
            &event_overrides,
            &working,
            from,
            to,
        )?);
        for year in first_year..=last_year {
            let Ok(year16) = u16::try_from(year) else {
                continue;
            };
            let codes = db
                .active_form_codes_for_year(&branch.tin, year16)
                .map_err(error)?;
            if codes.is_empty() {
                continue;
            }
            let drafts = db
                .list_draft_summaries(&branch.tin, year16)
                .map_err(error)?;
            let overrides = match &profile {
                Some(profile) => bir_core::forms::event_trigger::periodic_overrides(
                    &global,
                    profile,
                    Some(year16),
                ),
                None => global.clone(),
            };
            // A period that ended before the branch's business began is
            // not owed. The start is the EARLIEST known for the branch —
            // a certificate re-issued mid-life carries the re-issue
            // segment's date, never the first registration's. An
            // unreadable profile or facts record lists everything.
            let facts_start = db
                .effective_year_facts(&branch.tin, year16)
                .ok()
                .and_then(|facts| facts.facts.business_start_date);
            let start = profile
                .as_ref()
                .and_then(|profile| profile.earliest_business_start(facts_start));
            let deadlines = DeadlineResolver::filter_deadlines_for_listing(
                DeadlineResolver::deadlines_for_forms(&codes, year, &overrides),
                start,
                &drafts,
            );
            for deadline in deadlines {
                let Some(due) = deadline.final_deadline_date() else {
                    continue;
                };
                if due < from || due > to {
                    continue;
                }
                let (period, label) = period_label(&deadline.period);
                let draft = drafts.iter().find(|summary| {
                    summary.form_code == deadline.form_code && summary_period(summary) == period
                });
                let frequency = match deadline.period {
                    DeadlinePeriod::Monthly { .. } => "Monthly",
                    DeadlinePeriod::Quarterly { .. } => "Quarterly",
                    _ => "Annual",
                };
                let mut row = branch_fields(&branch);
                row.insert("form_code".into(), json!(deadline.form_code));
                row.insert("form_name".into(), json!(deadline.form_name));
                row.insert("frequency".into(), json!(frequency));
                row.insert("taxable_year".into(), json!(year));
                row.insert("period".into(), json!(period));
                row.insert("period_label".into(), json!(label));
                row.insert("due_date".into(), json!(due.format("%Y-%m-%d").to_string()));
                row.insert(
                    "status".into(),
                    json!(
                        draft.map_or_else(|| "Not started".to_string(), |d| status_name(&d.status))
                    ),
                );
                row.insert(
                    "submitted_dry_run".into(),
                    json!(match draft {
                        Some(draft) => dry_run(db, draft)?,
                        None => false,
                    }),
                );
                row.insert("draft_id".into(), json!(draft.map(|d| d.id)));
                let key = match draft {
                    Some(draft) => db.draft_period_column(draft.id).map_err(error)?,
                    None => None,
                };
                row.insert("return_key".into(), json!(key));
                rows.push(Value::Object(row));
            }
        }
    }
    rows.sort_by(|a, b| {
        a["due_date"]
            .as_str()
            .cmp(&b["due_date"].as_str())
            .then(
                a["taxpayer_name"]
                    .as_str()
                    .cmp(&b["taxpayer_name"].as_str()),
            )
            .then(a["form_code"].as_str().cmp(&b["form_code"].as_str()))
    });
    Ok(rows)
}

/// A Submitted return whose send was only simulated: its send state is
/// `test_sent` (`send_state.rs`, from the worker's `submitted_dry_run`).
fn dry_run(db: &Database, summary: &FormDraftSummary) -> Result<bool, HostError> {
    if summary.status != FilingStatus::Submitted {
        return Ok(false);
    }
    let send = crate::send_state::stored_send(db, summary.id).map_err(error)?;
    Ok(send["stage"] == "test_sent")
}

/// The dated rows of a branch's saved as-needed returns, any taxable year,
/// that hold an entered trigger date due in `[from, to]`
/// (`event_trigger::dated_event_returns`). A saved return is its own
/// evidence the form is filed, so these do not depend on the year's forms.
fn as_needed_rows(
    db: &Database,
    branch: &BranchRef,
    overrides: &[DeadlineOverride],
    working: &BusinessDayCalendar,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Value>, HostError> {
    let mut rows = Vec::new();
    for dated in
        bir_core::forms::event_trigger::dated_event_returns(db, &branch.tin, overrides, working)
            .map_err(error)?
    {
        let (summary, trigger, deadline) = (&dated.summary, dated.trigger, &dated.deadline);
        let Some(due) = deadline.final_deadline_date() else {
            continue;
        };
        if due < from || due > to {
            continue;
        }
        let mut row = branch_fields(branch);
        row.insert("form_code".into(), json!(summary.form_code));
        row.insert("form_name".into(), json!(deadline.form_name));
        row.insert("frequency".into(), json!("As needed"));
        row.insert("taxable_year".into(), json!(summary.taxable_year));
        row.insert("period".into(), json!(summary_period(summary)));
        row.insert(
            "period_label".into(),
            json!(format!(
                "{} {}",
                trigger.rule.trigger,
                trigger.date.format("%b %-d, %Y")
            )),
        );
        row.insert("due_date".into(), json!(due.format("%Y-%m-%d").to_string()));
        row.insert("status".into(), json!(status_name(&summary.status)));
        row.insert("submitted_dry_run".into(), json!(dry_run(db, summary)?));
        row.insert("draft_id".into(), json!(summary.id));
        row.insert(
            "return_key".into(),
            json!(db.draft_period_column(summary.id).map_err(error)?),
        );
        rows.push(Value::Object(row));
    }
    Ok(rows)
}

/// The as-needed forms each branch files in `year` (its yearly forms the
/// calendar files as needed), each with its saved returns that hold no
/// trigger date yet. Branches in `list_taxpayers` order, forms by code.
fn as_needed_form_rows(db: &Database, year: u16) -> Result<Vec<Value>, HostError> {
    let mut rows = Vec::new();
    for branch in branches(db)? {
        let mut codes: Vec<String> = db
            .active_form_codes_for_year(&branch.tin, year)
            .map_err(error)?
            .into_iter()
            .filter(|code| DeadlineResolver::is_as_needed(code))
            .collect();
        if codes.is_empty() {
            continue;
        }
        codes.sort();
        let drafts = db.list_draft_summaries(&branch.tin, year).map_err(error)?;
        for code in codes {
            let rule = event_due_rule(&code);
            let mut undated = Vec::new();
            for summary in drafts.iter().filter(|summary| summary.form_code == code) {
                if db.draft_event_trigger(summary.id).map_err(error)?.is_some() {
                    continue;
                }
                undated.push(json!({
                    "draft_id": summary.id,
                    "period": summary_period(summary),
                    "return_key": db.draft_period_column(summary.id).map_err(error)?,
                    "status": status_name(&summary.status),
                    "submitted_dry_run": dry_run(db, summary)?,
                    "updated_at": summary.updated_at,
                }));
            }
            let form_name = bir_core::forms::FORM_REGISTRY
                .iter()
                .find(|form| form.code == code)
                .map_or(code.as_str(), |form| form.title);
            let mut row = branch_fields(&branch);
            row.insert("form_code".into(), json!(code));
            row.insert("form_name".into(), json!(form_name));
            row.insert("taxable_year".into(), json!(year));
            row.insert("trigger".into(), json!(rule.map(|rule| rule.trigger)));
            row.insert(
                "due_rule".into(),
                json!(rule.map_or("Upon the transaction or event", |rule| rule.description)),
            );
            row.insert("undated".into(), Value::Array(undated));
            rows.push(Value::Object(row));
        }
    }
    Ok(rows)
}

fn as_needed_forms(arguments: &gpui_shell::HostArguments) -> HostResult {
    let year = arguments.integer(0)?;
    let year =
        u16::try_from(year).map_err(|_| HostError::new(format!("a tax year, got {year}")))?;
    with_reader(|db| serialize(&as_needed_form_rows(db, year)?))
}

fn deadlines_between(arguments: &gpui_shell::HostArguments) -> HostResult {
    let from = parse_date(arguments.string(0)?)?;
    let to = parse_date(arguments.string(1)?)?;
    with_reader(|db| serialize(&deadline_rows(db, from, to)?))
}

/// Saved (Draft) and/or filed (anything past Draft) returns across every
/// branch, newest first.
fn return_rows(db: &Database, which: &str) -> Result<Vec<Value>, HostError> {
    let want_filed = matches!(which, "filed" | "all");
    let want_saved = matches!(which, "saved" | "all");
    if !want_filed && !want_saved {
        return Err(HostError::new(format!(
            "list_returns takes \"filed\", \"saved\" or \"all\", got {which:?}"
        )));
    }
    let branches = branches(db)?;
    // Filed returns come from one query (the notifications poll reads them
    // every 30 s); saved drafts are listed per branch and year.
    let mut summaries: Vec<FormDraftSummary> = Vec::new();
    if want_filed {
        summaries.extend(db.list_all_filed_submissions().map_err(error)?);
    }
    if want_saved {
        for branch in &branches {
            for year in FIRST_TAX_YEAR..=current_year() + 1 {
                summaries.extend(
                    db.list_draft_summaries(&branch.tin, year)
                        .map_err(error)?
                        .into_iter()
                        .filter(|summary| summary.status == FilingStatus::Draft),
                );
            }
        }
    }
    let confirmation_scope = crate::account_confirmations_module::current_scope().map_err(error)?;
    let mut rows = Vec::new();
    for summary in summaries {
        // A return whose TIN no longer matches a branch (a removed profile)
        // has nobody to show it under.
        let Some(branch) = branches.iter().find(|branch| branch.tin == summary.tin) else {
            continue;
        };
        let mut row = branch_fields(branch);
        row.insert("id".into(), json!(summary.id));
        row.insert("form_code".into(), json!(summary.form_code));
        row.insert("taxable_year".into(), json!(summary.taxable_year));
        row.insert("period".into(), json!(summary_period(&summary)));
        row.insert("period_label".into(), json!(summary_label(&summary)));
        row.insert("status".into(), json!(status_name(&summary.status)));
        row.insert("updated_at".into(), json!(summary.updated_at));
        row.insert(
            "return_key".into(),
            json!(db.draft_period_column(summary.id).map_err(error)?),
        );
        row.insert(
            "submitted_via_relay".into(),
            json!(db.draft_submitted_via_relay(summary.id).map_err(error)?),
        );
        row.insert(
            "confirmation_owner_only".into(),
            json!(
                !db.letter_comes_here(
                    &summary.tin,
                    db.draft_confirmation_owner_only(summary.id)
                        .map_err(error)?,
                )
            ),
        );
        row.insert(
            "send".into(),
            crate::send_state::stored_send(db, summary.id).map_err(error)?,
        );
        row.insert(
            "account_confirmation".into(),
            confirmation_scope
                .as_ref()
                .map(|scope| {
                    crate::account_confirmations_module::confirmation_json_for_draft_id_in_scope(
                        db, scope, summary.id,
                    )
                })
                .transpose()
                .map_err(error)?
                .unwrap_or(Value::Null),
        );
        rows.push(Value::Object(row));
    }
    rows.sort_by(|a, b| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()));
    Ok(rows)
}

/// The design's earliest tax year; the bound itself is enforced in bir-core.
const FIRST_TAX_YEAR: u16 = 2010;

fn current_year() -> u16 {
    use chrono::Datelike;
    u16::try_from(chrono::Local::now().year()).unwrap_or(2026)
}

fn list_returns(arguments: &gpui_shell::HostArguments) -> HostResult {
    let which = arguments.string(0)?.to_owned();
    with_reader(|db| serialize(&return_rows(db, &which)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bir_module::{to_json, use_ephemeral_database, with_database};
    use bir_core::profile::TaxpayerType;
    use bir_core::tax_profile::{BranchFacts, NewTaxpayer};
    use gpui_shell::HostArguments;

    const HEAD: &str = "12345678800000";

    fn args(values: &[&str]) -> HostArguments {
        HostArguments::new(
            values
                .iter()
                .map(|v| gpui_shell::HostValue::Str(v.to_string())),
        )
    }

    /// "Example Trading Corp" filing 1601C in 2026, with a saved January draft.
    fn setup() {
        use_ephemeral_database();
        with_database(|db| {
            db.create_taxpayer(NewTaxpayer {
                tin_root: "123456788".into(),
                name: "Example Trading Corp".into(),
                taxpayer_type: TaxpayerType::Corporation,
                birth_date: None,
                head_office: BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "1 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000000".into(),
                    email: "office@example.com".into(),
                },
            })
            .unwrap();
            db.set_yearly_forms(HEAD, 2026, &["1601C"]).unwrap();
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let draft = bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, 1);
            db.save_1601c_draft(&draft).unwrap();
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn deadlines_between_lists_each_filed_form_with_its_return_status() {
        setup();
        let rows = to_json(&deadlines_between(&args(&["2026-01-01", "2026-12-31"])).unwrap());
        let rows = rows.as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(
            rows.iter()
                .all(|r| r["form_code"] == "1601C" && r["tin"] == HEAD)
        );
        let january = rows
            .iter()
            .find(|r| r["taxable_year"] == 2026 && r["period"] == 1)
            .expect("January 2026 1601C deadline");
        assert_eq!(january["status"], "Draft");
        assert_eq!(january["return_key"], 1, "the saved return opens exactly");
        assert_eq!(january["period_label"], "January 2026");
        assert_eq!(january["taxpayer_name"], "Example Trading Corp");
        let february = rows.iter().find(|r| r["period"] == 2).unwrap();
        assert_eq!(february["status"], "Not started");
        assert!(february["return_key"].is_null());
        let dates: Vec<&str> = rows
            .iter()
            .map(|r| r["due_date"].as_str().unwrap())
            .collect();
        let mut sorted = dates.clone();
        sorted.sort_unstable();
        assert_eq!(dates, sorted, "rows come oldest deadline first");
    }

    /// The iPad fault: a business that began 2026-10-01 owes no quarterly
    /// return for a quarter that ended before it began; the start year's
    /// annual return it does owe.
    #[test]
    fn deadlines_between_omits_periods_ended_before_the_business_started() {
        setup();
        with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1701", "1701Q", "2550Q", "2551Q"])
                .unwrap();
            db.set_year_facts(
                HEAD,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    business_start_date: Some(Some(
                        chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        // Q4's due dates land in early 2027, so the window runs past the
        // year; every 2026 row is what Home and Calendar would list.
        let rows = to_json(&deadlines_between(&args(&["2026-01-01", "2027-12-31"])).unwrap());
        let rows: Vec<_> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["taxable_year"] == 2026)
            .collect();
        let dump: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r["form_code"].as_str().unwrap_or("?").to_string(),
                    r["period"].clone(),
                )
            })
            .collect();
        for code in ["2550Q", "2551Q"] {
            let quarters: Vec<i64> = rows
                .iter()
                .filter(|r| r["form_code"] == code)
                .map(|r| r["period"].as_i64().unwrap())
                .collect();
            assert_eq!(
                quarters,
                [4],
                "{code}: only the quarter containing the start is owed; all rows {dump:?}"
            );
        }
        assert!(
            rows.iter().all(|r| r["form_code"] != "1701Q"),
            "1701Q has only Q1-Q3, all ended before the start; rows {dump:?}"
        );
        assert!(
            rows.iter()
                .any(|r| r["form_code"] == "1701" && r["frequency"] == "Annual"),
            "the start year's annual return is owed"
        );
    }

    /// A return already saved for a period before the start date is
    /// evidence the start is wrong: nothing is filtered for the branch.
    #[test]
    fn deadlines_between_lists_everything_when_a_saved_return_predates_the_start() {
        setup();
        with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1701", "1701Q", "2550Q", "2551Q"])
                .unwrap();
            db.set_year_facts(
                HEAD,
                2026,
                &bir_core::tax_profile::YearFactsPatch {
                    business_start_date: Some(Some(
                        chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let first_quarter =
                bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 1);
            db.save_2551q_draft(&first_quarter).unwrap();
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&args(&["2026-01-01", "2027-12-31"])).unwrap());
        let rows: Vec<_> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["taxable_year"] == 2026 && r["form_code"] == "2551Q")
            .collect();
        let quarters: Vec<i64> = rows.iter().map(|r| r["period"].as_i64().unwrap()).collect();
        assert_eq!(
            quarters,
            [1, 2, 3, 4],
            "the saved Q1 return proves the business ran before October"
        );
    }

    #[test]
    fn deadlines_between_refuses_a_date_that_is_not_iso() {
        setup();
        let error = deadlines_between(&args(&["01/01/2026", "2026-12-31"])).unwrap_err();
        assert!(error.message().contains("YYYY-MM-DD"));
    }

    /// "Example Trading Corp" files 1601C and the as-needed 1600WP, 2200A
    /// and 2553 in 2026, with a 2200A return for a removal on Wednesday
    /// October 7, a 1600WP return for a withholding on Monday October 5
    /// (20 days later is Sunday October 25), and a 2000OT return with no
    /// transaction date yet.
    fn setup_as_needed() {
        setup();
        with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1601C", "1600WP", "2200A", "2553"])
                .unwrap();
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut removal =
                bir_core::forms::form_2200a::Form2200ADraft::new_from_profile(&profile, 2026, 10);
            removal.day = 7;
            removal.lifecycle.trigger_date_entered = true;
            db.save_queueable_draft(&removal).unwrap();
            let mut withholding =
                bir_core::forms::form_1600wp::Form1600WpDraft::new_from_profile(&profile, 2026, 10);
            withholding.day = 5;
            withholding.lifecycle.trigger_date_entered = true;
            db.save_queueable_draft(&withholding).unwrap();
            let undated =
                bir_core::forms::form_2000ot::Form2000OTDraft::new_from_profile(&profile, 2026);
            db.save_queueable_draft(&undated).unwrap();
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_dated_as_needed_return_is_a_deadline_row_due_from_its_trigger() {
        setup_as_needed();
        let rows = to_json(&deadlines_between(&args(&["2026-10-01", "2026-10-31"])).unwrap());
        let rows = rows.as_array().unwrap();
        let removal = rows
            .iter()
            .find(|r| r["form_code"] == "2200A")
            .expect("the 2200A return");
        assert_eq!(removal["frequency"], "As needed");
        assert_eq!(removal["period_label"], "Removal Oct 7, 2026");
        assert_eq!(removal["due_date"], "2026-10-07", "due on removal");
        assert_eq!(removal["status"], "Draft");
        assert_eq!(removal["taxable_year"], 2026);
        assert!(
            removal["return_key"].is_number(),
            "opens exactly that return"
        );
        let withholding = rows.iter().find(|r| r["form_code"] == "1600WP").unwrap();
        assert_eq!(withholding["period_label"], "Withholding Oct 5, 2026");
        assert_eq!(
            withholding["due_date"], "2026-10-26",
            "20 days after withholding, moved off Sunday"
        );
        assert!(
            rows.iter()
                .all(|r| r["form_code"] != "2000OT" && r["form_code"] != "2553"),
            "a return with no trigger date and a form with no return have no row"
        );
        // The periodic rows are as before: 1601C's September return, due
        // October 12 (October 10 is a Saturday).
        let periodic: Vec<_> = rows
            .iter()
            .filter(|r| r["frequency"] != "As needed")
            .map(|r| {
                (
                    r["form_code"].as_str().unwrap(),
                    r["period_label"].as_str().unwrap(),
                    r["due_date"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(periodic, [("1601C", "September 2026", "2026-10-12")]);
        let outside = to_json(&deadlines_between(&args(&["2026-11-01", "2026-12-31"])).unwrap());
        assert!(
            outside
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["frequency"] != "As needed"),
            "a due date outside the window is not listed"
        );
    }

    #[test]
    fn as_needed_forms_lists_the_year_s_as_needed_forms_with_undated_returns() {
        setup_as_needed();
        let rows = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        let rows = rows.as_array().unwrap();
        let listed: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r["form_code"].as_str().unwrap(),
                    r["trigger"].as_str(),
                    r["undated"].as_array().unwrap().len(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("1600WP", Some("Withholding"), 0),
                ("2200A", Some("Removal"), 0),
                ("2553", None, 0),
            ],
            "only the year's as-needed forms; 1601C is periodic, 2000OT is not in the forms"
        );
        assert!(
            rows.iter()
                .all(|r| r["tin"] == HEAD && r["taxable_year"] == 2026)
        );
        assert_eq!(
            rows[0]["due_rule"],
            "Within 20 days from the date the tax was deducted and withheld"
        );
        assert!(!rows[0]["form_name"].as_str().unwrap().is_empty());
        let none = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2025.0)])).unwrap(),
        );
        assert!(none.as_array().unwrap().is_empty(), "no forms in 2025");
    }

    #[test]
    fn an_undated_return_stays_in_the_as_needed_list() {
        setup_as_needed();
        with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["2000OT"]).unwrap();
            Ok(())
        })
        .unwrap();
        let rows = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["form_code"], "2000OT");
        assert_eq!(rows[0]["trigger"], "Transaction");
        let undated = rows[0]["undated"].as_array().unwrap();
        assert_eq!(undated.len(), 1);
        assert_eq!(undated[0]["status"], "Draft");
        assert_eq!(undated[0]["submitted_dry_run"], false, "a draft");
        assert!(undated[0]["draft_id"].is_number());
        let calendar = to_json(&deadlines_between(&args(&["2026-01-01", "2027-12-31"])).unwrap());
        assert!(
            calendar
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["form_code"] != "2000OT")
        );
    }

    /// Review F1: a 1600WP for September 2026 started on any day and saved
    /// untouched holds the date its constructor pre-filled, not one the
    /// filer entered: no dated row, listed with no withholding date yet.
    /// The same return with its date typed is a dated row.
    #[test]
    fn an_untouched_prefilled_return_is_undated_until_its_date_is_typed() {
        setup();
        let id = with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1600WP"]).unwrap();
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let draft =
                bir_core::forms::form_1600wp::Form1600WpDraft::new_from_profile(&profile, 2026, 9);
            Ok(db.save_queueable_draft(&draft).unwrap())
        })
        .unwrap();
        let window = args(&["2026-01-01", "2027-12-31"]);
        let rows = to_json(&deadlines_between(&window).unwrap());
        assert!(rows.as_array().unwrap().is_empty(), "no dated row: {rows}");
        let listed = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        assert_eq!(listed[0]["form_code"], "1600WP");
        assert_eq!(listed[0]["undated"][0]["draft_id"], id);
        with_database(|db| {
            let mut draft = db
                .list_queueable_drafts::<bir_core::forms::form_1600wp::Form1600WpDraft>(HEAD, 2026)
                .unwrap()
                .into_iter()
                .map(|(_, draft)| draft)
                .next()
                .unwrap();
            draft.day = 14;
            draft.lifecycle.trigger_date_entered = true;
            db.save_queueable_draft(&draft).unwrap();
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&window).unwrap());
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["period_label"], "Withholding Sep 14, 2026");
        assert_eq!(rows[0]["due_date"], "2026-10-05", "20 days is a Sunday");
        let listed = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        assert!(listed[0]["undated"].as_array().unwrap().is_empty());
    }

    /// Review F24: an as-needed return is listed by its due date whatever
    /// taxable year it is filed under: an estate return kept under 2024
    /// for a death on January 10, 2026 is due January 11, 2027 (a year
    /// later is a Sunday), in a window the old year scan never reached.
    #[test]
    fn an_as_needed_return_of_any_taxable_year_is_listed_by_its_due_date() {
        setup();
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut estate =
                bir_core::forms::form_1801::Form1801Draft::new_from_profile(&profile, 2024, 1);
            (estate.death_month, estate.death_day, estate.death_year) = (1, 10, 2026);
            db.save_queueable_draft(&estate).unwrap();
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&args(&["2027-01-01", "2027-01-31"])).unwrap());
        let rows: Vec<&Value> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["frequency"] == "As needed")
            .collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["form_code"], "1801");
        assert_eq!(rows[0]["taxable_year"], 2024);
        assert_eq!(rows[0]["period_label"], "Death Jan 10, 2026");
        assert_eq!(rows[0]["due_date"], "2027-01-11");
    }

    /// Round 2, item 5: a deadline override on the taxpayer's own profile
    /// moves Home's rows exactly as it moves the Google Calendar events:
    /// the 1600WP withholding of October 5 (due Monday October 26) and
    /// 1601C September (due Monday October 12), both moved by the profile.
    #[test]
    fn home_and_the_calendar_sync_agree_on_a_profile_overridden_date() {
        setup_as_needed();
        let profile = with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut version = bir_core::profile::TaxProfileVersion::from_profile_backfill(&profile);
            version.id = "user-version".into();
            version.source = bir_core::profile::TaxProfileVersionSource::UserOverride;
            version.status = bir_core::profile::TaxProfileVersionStatus::NeedsReview;
            let moved = |id: &str, code: &str, from: (u32, u32), to: (u32, u32)| {
                bir_core::profile::ProfileDeadlineOverride {
                    id: id.into(),
                    title: "Profile extension".into(),
                    source_reference: "RMC test".into(),
                    affected_form_codes: vec![code.into()],
                    original_deadline: NaiveDate::from_ymd_opt(2026, from.0, from.1).unwrap(),
                    adjusted_deadline: NaiveDate::from_ymd_opt(2026, to.0, to.1).unwrap(),
                    reason: None,
                }
            };
            version.deadline_overrides = vec![
                moved("wp", "1600WP", (10, 26), (11, 3)),
                moved("c", "1601C", (10, 12), (10, 20)),
            ];
            profile.profile_versions = vec![version];
            // Confirmed as the app confirms one: with a reviewed plan.
            let plan = profile
                .profile_version_confirmation_plan(
                    "user-version",
                    NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
                )
                .unwrap();
            assert!(profile.apply_profile_version_confirmation_plan(&plan));
            Ok(db
                .save_profile_with_confirmation_plan(profile, &plan)
                .unwrap())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&args(&["2026-10-01", "2026-11-30"])).unwrap());
        let home = |code: &str, label_start: &str| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| {
                    r["form_code"] == code
                        && r["period_label"].as_str().unwrap().starts_with(label_start)
                })
                .unwrap_or_else(|| panic!("{code} {label_start}"))["due_date"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let (events, _) = with_database(|db| {
            Ok(bir_core::google_calendar::build_desired_events(db, &profile).unwrap())
        })
        .unwrap();
        let synced = |key_part: &str| {
            events
                .iter()
                .find(|event| event.obligation_key.contains(key_part))
                .unwrap_or_else(|| panic!("{key_part}"))
                .body["start"]["date"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(home("1600WP", "Withholding"), "2026-11-03");
        assert_eq!(synced(":1600WP:return-"), "2026-11-03");
        assert_eq!(home("1601C", "September"), "2026-10-20");
        assert_eq!(synced("2026:1601C:m09"), "2026-10-20");
    }

    /// Decision P4-3: 1606 is as needed. Home lists it under "As needed"
    /// while its sale date is not entered; a return holding its sale date
    /// (Friday September 18, 2026) is a dated row due October 12 (the 10th
    /// is a Saturday), and syncs to the Google Calendar the same.
    #[test]
    fn form_1606_is_listed_as_needed_and_dated_by_its_sale() {
        setup();
        let profile = with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1606"]).unwrap();
            Ok(db.get_profile(HEAD).unwrap().unwrap())
        })
        .unwrap();
        let listed = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["form_code"], "1606");
        assert_eq!(listed[0]["trigger"], "Sale");
        assert!(listed[0]["undated"].as_array().unwrap().is_empty());
        let window = args(&["2026-01-01", "2027-12-31"]);
        assert!(
            to_json(&deadlines_between(&window).unwrap())
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["form_code"] != "1606"),
            "no monthly 1606 rows"
        );
        with_database(|db| {
            let mut sale =
                bir_core::forms::form_1606::Form1606Draft::new_from_profile(&profile, 2026, 1);
            (
                sale.transaction_month,
                sale.transaction_day,
                sale.transaction_year,
            ) = (9, 18, 2026);
            sale.lifecycle.trigger_date_entered = true;
            db.save_queueable_draft(&sale).unwrap();
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&window).unwrap());
        let dated: Vec<&Value> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["form_code"] == "1606")
            .collect();
        assert_eq!(dated.len(), 1);
        assert_eq!(dated[0]["frequency"], "As needed");
        assert_eq!(dated[0]["period_label"], "Sale Sep 18, 2026");
        assert_eq!(dated[0]["due_date"], "2026-10-12");
        let (events, _) = with_database(|db| {
            Ok(bir_core::google_calendar::build_desired_events(db, &profile).unwrap())
        })
        .unwrap();
        let event = events
            .iter()
            .find(|event| event.form_code == "1606")
            .expect("the 1606 return syncs");
        assert!(event.obligation_key.contains(":1606:return-"));
        assert_eq!(event.body["start"]["date"], "2026-10-12");
    }

    /// Decision P5-9: the penalty clock uses exactly the Calendar's
    /// override set. An override saved only in the 2027 Forms Set (a
    /// profile version effective January 1, 2027) moves the 2026 sale's
    /// 1606 deadline from October 12 to October 20, 2026 on the Calendar
    /// and in the penalty due date the open page computes from; a typed
    /// penalty amount stays as entered.
    #[test]
    fn a_2027_forms_set_override_moves_a_2026_sale_on_the_calendar_and_its_penalties() {
        use bir_core::forms::form_1606::Form1606Draft;
        use bir_core::penalties::PenaltyComponent;

        setup();
        let window = args(&["2026-09-01", "2026-12-31"]);
        let due = |rows: &Value| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["form_code"] == "1606")
                .expect("the dated 1606 row")["due_date"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let profile = with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["1606"]).unwrap();
            db.set_yearly_forms(HEAD, 2027, &["1606"]).unwrap();
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut sale = Form1606Draft::new_from_profile(&profile, 2026, 1);
            (
                sale.transaction_month,
                sale.transaction_day,
                sale.transaction_year,
            ) = (9, 18, 2026);
            sale.lifecycle.trigger_date_model = true;
            sale.lifecycle.trigger_date_entered = true;
            sale.lifecycle.trigger_parts_typed = vec![
                "transaction_day".into(),
                "transaction_month".into(),
                "transaction_year".into(),
            ];
            sale.penalty
                .penalty_overrides
                .set(PenaltyComponent::Compromise, Some(500.0));
            db.save_queueable_draft(&sale).unwrap();
            Ok(profile)
        })
        .unwrap();
        let penalty_due = |profile: &bir_core::profile::TaxpayerProfile| {
            with_database(|db| {
                let (_, draft) = db
                    .list_queueable_drafts::<Form1606Draft>(HEAD, 2026)
                    .unwrap()
                    .pop()
                    .expect("the stored sale");
                Ok(crate::screen_form_module::finish(db, profile, draft).unwrap())
            })
            .unwrap()
        };
        assert_eq!(
            due(&to_json(&deadlines_between(&window).unwrap())),
            "2026-10-12"
        );
        assert_eq!(penalty_due(&profile)["penalty_due_date"], "2026-10-12");

        let profile = with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut version = bir_core::profile::TaxProfileVersion::from_profile_backfill(&profile);
            version.id = "forms-set-2027".into();
            version.source = bir_core::profile::TaxProfileVersionSource::UserOverride;
            version.status = bir_core::profile::TaxProfileVersionStatus::NeedsReview;
            version.deadline_overrides = vec![bir_core::profile::ProfileDeadlineOverride {
                id: "sale".into(),
                title: "Profile extension".into(),
                source_reference: "RMC test".into(),
                affected_form_codes: vec!["1606".into()],
                original_deadline: NaiveDate::from_ymd_opt(2026, 10, 12).unwrap(),
                adjusted_deadline: NaiveDate::from_ymd_opt(2026, 10, 20).unwrap(),
                reason: None,
            }];
            profile.profile_versions = vec![version];
            let plan = profile
                .profile_version_confirmation_plan(
                    "forms-set-2027",
                    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                )
                .unwrap();
            assert!(profile.apply_profile_version_confirmation_plan(&plan));
            Ok(db
                .save_profile_with_confirmation_plan(profile, &plan)
                .unwrap())
        })
        .unwrap();
        assert!(
            bir_core::integration::profile_deadline_overrides_for_year(&profile, 2026).is_empty(),
            "the override belongs to 2027 only"
        );
        assert_eq!(
            due(&to_json(&deadlines_between(&window).unwrap())),
            "2026-10-20"
        );
        let opened = penalty_due(&profile);
        assert_eq!(opened["penalty_due_date"], "2026-10-20");
        assert_eq!(opened["compromise"], 500.0, "the typed amount stays");
        assert_eq!(opened["penalty_overrides"]["compromise"], 500.0);
    }

    /// Round 3, item 5: a profile row that cannot be read skips that
    /// branch's profile overrides only; the feed still lists every branch.
    #[test]
    fn an_unreadable_profile_does_not_empty_the_feed() {
        setup();
        with_database(|db| {
            db.create_taxpayer(NewTaxpayer {
                tin_root: "987654321".into(),
                name: "Second Example Inc".into(),
                taxpayer_type: TaxpayerType::Corporation,
                birth_date: None,
                head_office: BranchFacts {
                    rdo_code: "040".into(),
                    registered_address: "2 Example Street, Pasig".into(),
                    zip_code: "1600".into(),
                    phone: "0280000001".into(),
                    email: "second@example.com".into(),
                },
            })
            .unwrap();
            db.set_yearly_forms("98765432100000", 2026, &["1601C"])
                .unwrap();
            db.conn_for_tests()
                .execute(
                    "UPDATE profiles SET data_json = '{not json' WHERE tin = ?1",
                    [HEAD],
                )
                .unwrap();
            assert!(db.get_profile(HEAD).is_err(), "the row is unreadable");
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&args(&["2026-10-01", "2026-10-31"])).unwrap());
        let tins: std::collections::BTreeSet<&str> = rows
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["tin"].as_str().unwrap())
            .collect();
        assert!(tins.contains("98765432100000"), "{rows}");
    }

    /// The field names `interface <name>` declares in DECLARATIONS, sorted.
    fn declared_fields(name: &str) -> Vec<&'static str> {
        let start = DECLARATIONS
            .find(&format!("export interface {name} {{"))
            .unwrap_or_else(|| panic!("interface {name}"));
        let body = &DECLARATIONS[start..];
        let body = &body[body.find('{').unwrap() + 1..body.find('}').unwrap()];
        let mut fields: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("/**") && !line.starts_with('*'))
            .filter_map(|line| {
                line.split_once(':')
                    .map(|(field, _)| field.trim_end_matches('?'))
            })
            .collect();
        fields.sort_unstable();
        fields
    }

    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    /// Review F26: the field names home.js reads from the as-needed rows,
    /// pinned so the host and the page cannot drift (the DECLARATIONS
    /// interfaces name the same fields).
    #[test]
    fn the_as_needed_json_field_names_are_pinned() {
        setup_as_needed();
        let rows = to_json(&deadlines_between(&args(&["2026-10-01", "2026-10-31"])).unwrap());
        let dated = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["frequency"] == "As needed")
            .unwrap();
        let periodic = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["frequency"] != "As needed")
            .unwrap();
        let row_fields = [
            "branch_code",
            "branch_count",
            "branch_name",
            "draft_id",
            "due_date",
            "form_code",
            "form_name",
            "frequency",
            "period",
            "period_label",
            "return_key",
            "status",
            "submitted_dry_run",
            "taxable_year",
            "taxpayer_name",
            "tin",
            "tin_root",
        ];
        assert_eq!(
            keys(dated),
            row_fields,
            "a dated as-needed row is a DeadlineRow"
        );
        assert_eq!(keys(periodic), row_fields);
        with_database(|db| {
            db.set_yearly_forms(HEAD, 2026, &["2000OT", "2553"])
                .unwrap();
            Ok(())
        })
        .unwrap();
        let forms = to_json(
            &as_needed_forms(&HostArguments::new([gpui_shell::HostValue::Number(2026.0)])).unwrap(),
        );
        let with_undated = forms
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["form_code"] == "2000OT")
            .unwrap();
        assert_eq!(
            keys(with_undated),
            [
                "branch_code",
                "branch_count",
                "branch_name",
                "due_rule",
                "form_code",
                "form_name",
                "taxable_year",
                "taxpayer_name",
                "tin",
                "tin_root",
                "trigger",
                "undated",
            ]
        );
        assert_eq!(
            keys(&with_undated["undated"][0]),
            [
                "draft_id",
                "period",
                "return_key",
                "status",
                "submitted_dry_run",
                "updated_at"
            ]
        );
        // And each TypeScript interface declares exactly those fields.
        assert_eq!(declared_fields("DeadlineRow"), keys(dated));
        assert_eq!(declared_fields("AsNeededForm"), keys(with_undated));
        assert_eq!(
            declared_fields("AsNeededReturn"),
            keys(&with_undated["undated"][0])
        );
    }

    #[test]
    fn list_returns_separates_saved_from_filed() {
        setup();
        let saved = to_json(&list_returns(&args(&["saved"])).unwrap());
        let saved = saved.as_array().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0]["form_code"], "1601C");
        assert_eq!(saved[0]["status"], "Draft");
        assert_eq!(saved[0]["period_label"], "January 2026");
        assert_eq!(
            saved[0]["return_key"], 1,
            "a 1601C return's stored key is its month"
        );
        let filed = to_json(&list_returns(&args(&["filed"])).unwrap());
        assert!(filed.as_array().unwrap().is_empty());
        let all = to_json(&list_returns(&args(&["all"])).unwrap());
        assert_eq!(all.as_array().unwrap().len(), 1);
        assert!(list_returns(&args(&["everything"])).is_err());
    }

    #[test]
    fn list_returns_says_which_filed_returns_went_to_the_mock_relay() {
        setup();
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            for (month, via_relay, owner_only) in [(2u8, true, false), (3, false, true)] {
                let draft =
                    bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, month);
                let id = db.save_1601c_draft(&draft).unwrap();
                // The worker's transition, as stored: Submitted with the send's facts in the lifecycle.
                db.conn_for_tests()
                    .execute(
                        &format!(
                            "UPDATE form_drafts SET status = 'Submitted',
                                    data_json = json_set(data_json,
                                        '$.status', 'Submitted',
                                        '$.submitted_via_relay', json('{via_relay}'),
                                        '$.submission_filename',
                                        '{HEAD}-1601Cv2018-{month:02}2026#123456788@buwiz.com#.xml',
                                        '$.relay_receipt', 'signed',
                                        '$.confirmation_owner_only', json('{owner_only}'))
                             WHERE id = ?1"
                        ),
                        [id],
                    )
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();
        let rows = to_json(&list_returns(&args(&["all"])).unwrap());
        let relayed = |month: u64| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["period"] == month)
                .unwrap()["submitted_via_relay"]
                .clone()
        };
        assert_eq!(
            relayed(2),
            true,
            "stored at submission, so it survives a restart"
        );
        assert_eq!(relayed(3), false, "a real send keeps BIR's wording");
        assert_eq!(relayed(1), false, "a draft was never sent");
        let row = |month: u64| {
            let rows = to_json(&list_returns(&args(&["all"])).unwrap());
            let mut rows = rows.as_array().unwrap().iter();
            rows.find(|r| r["period"] == month).unwrap().clone()
        };
        let owner_only = |month: u64| row(month)["confirmation_owner_only"].clone();
        assert_eq!(owner_only(3), true, "the file-grant fact reaches the row");
        assert_eq!(row(3)["send"]["line"], crate::send_state::OWNER_SENT_LINE);
        assert_eq!(owner_only(2), false);
        assert_eq!(owner_only(1), false, "a draft was never sent");

        with_database(|db| {
            crate::mail_module::tests::lend_mail(db, "123-456-788", "00000");
            Ok(())
        })
        .unwrap();
        assert_eq!(owner_only(3), false, "the owner lets this account read");
        assert_eq!(row(3)["send"]["line"], crate::send_state::FEED_SENT_LINE);
    }

    /// Each row says what the screens say about its send (send_state.rs):
    /// a Queued return the worker holds, one that waits for its next try, a
    /// Draft the server refused, a Submitted test send; a plain Draft and a
    /// Confirmed return say nothing; stored JSON its shape cannot read says
    /// nothing too.
    #[test]
    fn list_returns_says_what_each_send_is() {
        setup();
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            for (month, status, set) in [
                (2u8, "Queued", r#"json_set(data_json, '$.submission_error', 'Sign in to send returns.', '$.next_retry_at', '2026-11-24T07:40:00+00:00')"#),
                (3, "Queued", r#"json_set(data_json, '$.submission_error', 'BIR did not answer', '$.submission_attempts', 2, '$.next_retry_at', '2026-11-24T07:40:00+00:00')"#),
                (4, "Draft", r#"json_set(data_json, '$.submission_error', 'Not on your account. (tin_not_active)')"#),
                (5, "Confirmed", r#"json_set(data_json, '$.relay_receipt', 'a.b.c')"#),
                (6, "Queued", r#"'{broken'"#),
                (7, "Submitted", r#"json_set(data_json, '$.submitted_dry_run', json('true'), '$.relay_receipt', 'a.b.c')"#),
            ] {
                let draft = bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, month);
                let id = db.save_1601c_draft(&draft).unwrap();
                db.conn_for_tests()
                    .execute(
                        &format!(
                            "UPDATE form_drafts SET status = '{status}', data_json = {set} WHERE id = ?1"
                        ),
                        [id],
                    )
                    .unwrap();
                if status != "Draft" && month != 6 {
                    db.conn_for_tests()
                        .execute(
                            &format!(
                                "UPDATE form_drafts SET data_json = json_set(data_json, '$.status', '{status}') WHERE id = ?1"
                            ),
                            [id],
                        )
                        .unwrap();
                }
            }
            Ok(())
        })
        .unwrap();
        let rows = to_json(&list_returns(&args(&["all"])).unwrap());
        let send = |month: u64| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["period"] == month)
                .unwrap()["send"]
                .clone()
        };
        assert!(send(1).is_null(), "a plain draft");
        assert_eq!(send(2)["stage"], "held");
        assert_eq!(send(2)["line"], "Sign in to send returns.");
        assert_eq!(send(2)["next_try_at"], "2026-11-24T07:40:00+00:00");
        assert_eq!(send(3)["stage"], "waiting");
        assert_eq!(
            send(3)["line"],
            "Not sent yet: BIR did not answer. It tries again by itself."
        );
        assert_eq!(send(4)["stage"], "refused");
        assert_eq!(send(4)["code"], "tin_not_active");
        assert!(send(5).is_null(), "confirmed");
        assert!(send(6).is_null(), "unreadable stored JSON");
        assert_eq!(
            send(7)["stage"],
            "test_sent",
            "a test send, receipt and all"
        );
        assert_eq!(
            send(7)["line"],
            "Test send: not filed. Nothing reached the BIR."
        );
    }

    /// A deadline row says whether its Submitted send was only simulated
    /// (the screens keep it out of what counts as filed); a real send, a Draft
    /// and a deadline with no return say no.
    #[test]
    fn deadline_rows_say_which_submitted_send_was_a_dry_run() {
        setup();
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            for (month, dry) in [(2u8, true), (3, false)] {
                let draft = bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, month);
                let id = db.save_1601c_draft(&draft).unwrap();
                db.conn_for_tests()
                    .execute(
                        &format!(
                            "UPDATE form_drafts SET status = 'Submitted',
                                    data_json = json_set(data_json, '$.status', 'Submitted', '$.submitted_dry_run', json('{dry}'))
                             WHERE id = ?1"
                        ),
                        [id],
                    )
                    .unwrap();
            }
            Ok(())
        })
        .unwrap();
        let rows = to_json(&deadlines_between(&args(&["2026-01-01", "2026-12-31"])).unwrap());
        let dry = |month: u64| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["taxable_year"] == 2026 && r["period"] == month)
                .unwrap()["submitted_dry_run"]
                .clone()
        };
        assert_eq!(dry(1), false, "a draft");
        assert_eq!(dry(2), true, "a dry-run send");
        assert_eq!(dry(3), false, "a real send");
        assert_eq!(dry(4), false, "no return saved");
    }

    #[test]
    fn malformed_imported_provenance_does_not_hide_filed_returns() {
        setup();
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            for (month, data) in [
                (2u8, "{broken"),
                (3, r#"{"submitted_via_relay":"true"}"#),
                (4, r#"{"submitted_via_relay":1}"#),
                (5, r#"{"lifecycle":{"submitted_via_relay":true}}"#),
                (
                    6,
                    r#"{"submitted_via_relay":null,"lifecycle":{"submitted_via_relay":true}}"#,
                ),
                (7, r#"{"lifecycle":{"submitted_via_relay":"true"}}"#),
                (8, "{}"),
            ] {
                let draft =
                    bir_core::forms::Form1601CDraft::new_from_profile(&profile, 2026, month);
                let id = db.save_1601c_draft(&draft).unwrap();
                db.conn_for_tests()
                    .execute(
                        "UPDATE form_drafts SET status = 'Submitted', data_json = ?1 WHERE id = ?2",
                        (data, id),
                    )
                    .unwrap();
            }
            assert!(!db.draft_submitted_via_relay(i64::MAX).unwrap());
            Ok(())
        })
        .unwrap();
        let result = to_json(&list_returns(&args(&["filed"])).unwrap());
        let rows = result.as_array().unwrap();
        assert_eq!(rows.len(), 7);
        for row in rows {
            let month = row["period"].as_u64().unwrap();
            assert_eq!(row["submitted_via_relay"], matches!(month, 5 | 6));
        }
    }
}
