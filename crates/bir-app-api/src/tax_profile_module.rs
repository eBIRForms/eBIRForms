//! Tax-profile host functions: taxpayers, branches, tax years, yearly forms,
//! starter packs and form templates. Every rule (TIN shape, tax-year bound,
//! one template per form, the carry rule a snapshot pins by, the one-transaction TIN
//! move) lives in bir-core; this file only converts JSON in and out. The
//! account's TINs (`account_tins`, `activate_tin`) are read and added
//! through bir-submit's client.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::bir_submit::tins::{
    AccessRequestState, AccountTin, AccountTins, Next, ShareRole, TinKind, TinStatus,
};
use bir_core::bir_submit::verification::{
    AccountTaxProfile, TaxProfileHandoff, TaxProfilePaper, verification_paper_kind,
};
use bir_core::bir_submit::{PaperError, Submitter, TinKey, TinsError};
use bir_core::db::Database;
use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::agent::carry;
use bir_core::forms::registry::canonical_form_code;
use bir_core::profile::{
    EmailAuthMethod, IncomeTaxElection, TaxClassification, TaxpayerProfile, TaxpayerType,
};
use bir_core::tax_profile::{
    BranchFacts, BranchField, BranchUpdate, FieldSetting, FormTemplate, NewBranch, NewTaxpayer,
    ResolvedBranch, TaxProfileError, TaxpayerUpdate, TaxpayerWithBranches, format_tin_root,
    tax_year_bounds,
};
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};
use serde_json::Value;

use crate::bir_module::{database_handle, to_json, with_database, with_reader};

/// TypeScript appended to the `bir` module's declarations.
pub const DECLARATIONS: &str = r#"
export type BranchFieldName = "rdo_code" | "registered_address" | "zip_code" | "phone" | "email";
export interface BranchFacts {
    rdo_code: string;
    registered_address: string;
    zip_code: string;
    phone: string;
    email: string;
}
export type TinCopyState =
    | { state: "off" }
    | { state: "on"; hint: string }
    | { state: "waiting"; hint: string; effective_at: number; current_hint: string | null };
export interface Branch {
    tin: string;
    tin_display: string;
    tin_root: string;
    code: string;
    name: string;
    is_head_office: boolean;
    /** The TIN's Buwiz address the account gives for this branch's row: the BIR's confirmations arrive there. Read-only; null while the account carries none. */
    confirmation_email: string | null;
    /** The account row's confirmation-copy state, masked hints only; null where the account row omits it. */
    copy: TinCopyState | null;
    /** My TINs on the account site, where the copy is set; null when copy is absent. */
    copy_my_tins_url: string | null;
    facts: BranchFacts;
    inherited: BranchFieldName[];
}
export interface Taxpayer {
    tin_root: string;
    tin_display: string;
    name: string;
    taxpayer_type: "Individual" | "Corporation" | "Partnership" | "Cooperative" | "Estate" | "Trust";
    /** False for an account-synced profile whose type the server did not say. The stored `taxpayer_type` is then a placeholder until the person chooses one; forms and Activate stay closed. */
    taxpayer_type_confirmed: boolean;
    birth_date: string | null;
    needs_grouping_review: boolean;
    /** Every branch is archived (set_taxpayer_archived). Archived taxpayers stay listed. */
    archived: boolean;
    branches: Branch[];
}
export interface NewTaxpayerInput {
    tin_root: string;
    name: string;
    taxpayer_type: Taxpayer["taxpayer_type"];
    birth_date?: string | null;
    head_office: Partial<BranchFacts>;
}
export interface TaxpayerUpdateInput {
    name?: string;
    taxpayer_type?: Taxpayer["taxpayer_type"];
    /** "YYYY-MM-DD", or null to clear. Omitted: unchanged. */
    birth_date?: string | null;
}
export interface NewBranchInput {
    branch_code: string;
    name: string;
    fields?: Partial<Record<BranchFieldName, string | null>>;
}
export interface BranchUpdateInput {
    name?: string;
    fields?: Partial<Record<BranchFieldName, string | null>>;
}
export interface TaxYearBounds { min: number; max: number; }
export interface AddedTaxYear { year: number; copied_from: number | null; forms: string[]; }
export interface YearlyFormsChange { added: string[]; removed: string[]; forms: string[]; }
/** A setup (decision 14): the forms of a year and the facts they read. Never a date, a line of business or anything personal. */
export interface Setup {
    /** A built-in id such as "non_vat_professional", or "user-<n>" for one the user saved. */
    id: string;
    name: string;
    taxpayer_types: Taxpayer["taxpayer_type"][];
    forms: string[];
    facts: {
        tax_classification: YearFactsView["facts"]["tax_classification"];
        income_tax_election: YearFactsView["facts"]["income_tax_election"];
        eopt_tier: YearFactsView["facts"]["eopt_tier"];
        business_start_date: null;
        line_of_business: null;
        is_government_withholding_entity: boolean | null;
        atc_codes: string[];
    };
    built_in: boolean;
    /** The forms are added to the year's list instead of replacing it (Employer). */
    adds_forms: boolean;
}
export interface SetupApplied {
    /** The year's forms list afterwards. */
    forms: string[];
    /** Facts written. */
    set: Fact[];
    /** Facts already set to something else and left as they are (without `replace`, or a locked 8% or graduated choice). */
    kept: Fact[];
    election_locked: boolean;
    /** Templates copied (copy_setup_from only). */
    templates_copied: string[];
    /** Templates the target already had and kept (copy_setup_from only). */
    templates_kept: string[];
    /** Forms that were on the list, are not in the setup, and stay on it: without `replace` a setup only adds forms. Empty after a replace. */
    forms_kept: string[];
}
export interface FormTemplateSummary {
    form_code: string;
    updated_at: string;
    /** How many answers the template fixes (box keys it pins). */
    answers_kept: number;
    /** How many "Stop here" switches are on. */
    marked: number;
    source: string;
}
export function list_taxpayers(): Taxpayer[];
export function get_taxpayer(tin_root: string): Taxpayer | null;
/** Refuses TIN root 000000000 (reserved for the help desk admin). */
export function create_taxpayer(input: NewTaxpayerInput): Taxpayer;
export function update_taxpayer(tin_root: string, update: TaxpayerUpdateInput): Taxpayer;
/** Refuses TIN root 000000000; moving the solo owner keeps it the admin. */
export function move_taxpayer_tin(old_root: string, new_root: string): Taxpayer;
export function create_branch(tin_root: string, input: NewBranchInput): Branch;
export function update_branch(tin: string, update: BranchUpdateInput): Branch;
export function move_branch_code(tin: string, new_code: string): Branch;
export function suggest_next_branch_code(tin_root: string): string;
export function tax_year_bounds(): TaxYearBounds;
export function list_tax_years(tin: string): number[];
export function add_tax_year(tin: string, year: number, copy_forms: boolean): AddedTaxYear;
export function yearly_forms(tin: string, year: number): string[];
export function set_yearly_forms(tin: string, year: number, form_codes: string[]): YearlyFormsChange;
/** The setups for a taxpayer type: the built-in ones, then the user's. */
export function list_setups(taxpayer_type: Taxpayer["taxpayer_type"]): Setup[];
/** Set the year's forms (replaced, or added to for an `adds_forms` setup) and the setup's facts. A fact already set to something else is kept unless `replace`; a locked 8% or graduated choice always is. Never touches name, TIN, address or contact. */
export function apply_setup(tin: string, year: number, setup_id: string, replace?: boolean): SetupApplied;
/** Save the branch's year as a setup: its forms and facts, no dates, no line of business, nothing personal. */
export function save_setup(tin: string, year: number, name: string): Setup;
/** Delete one of the user's setups; a built-in one is refused. */
export function delete_setup(id: string): boolean;
/** Start `to_tin`'s year from `from_tin`'s: templates of its forms, its forms list and the facts a setup would hold. What the target already has is kept unless `replace`. */
export function copy_setup_from(from_tin: string, to_tin: string, year: number, replace?: boolean): SetupApplied;
export function list_form_templates(tin: string): FormTemplateSummary[];
export function create_template_from_latest(tin: string, form_code: string): FormTemplateSummary;
export function create_template_from_return(draft_id: number): FormTemplateSummary;
export function delete_form_template(tin: string, form_code: string): boolean;
/** Older form page only (`screen_form_open` now carries `stop_edits` and `stoppable`): `stops` are the boxes switched on as a stop, `markable` the boxes that may be one, radios by each radio's key. */
export interface TemplateStops { stops: string[]; markable: string[]; }
/** null when the branch has no template for the form. */
export function template_stops(tin: string, form_code: string): TemplateStops | null;
/** "Stop here": on true = always a stop, false = never a stop, null = back to automatic. Creates the template row when the branch has none for the form. Works for every form; a radio is switched as its item's group box. Returns the new switches, a radio item's for each of its radios (and, for the older page, `stops` and `markable`). */
export function set_template_stop(tin: string, form_code: string, box_key: string, on: boolean | null): { stop_edits: Record<string, boolean> } & TemplateStops;
/** The annual income-tax election for one taxable year, on the head office's year facts; refused for a year whose income type is not self-employed or mixed income, and for a change once a return carrying it was filed. */
export function record_income_tax_election(tin: string, year: number, election: "graduated" | "eight_percent"): boolean;
export type IncomeTaxElectionGap = "ready" | "not_individual" | "not_business_income";
export type IndividualIncomeType = "PurelyCompensation" | "SelfEmployed" | "MixedIncome";
/** Whether record_income_tax_election would accept the year, and if not what the tax profile lacks. A read. */
export interface IncomeTaxElectionReadiness {
    taxable_year: number;
    gap: IncomeTaxElectionGap;
    taxpayer_type: Taxpayer["taxpayer_type"] | null;
    classification: string | null;
    /** Always null: the year facts hold no start date for the income type. */
    since: string | null;
    /** Always null: any date may be confirmed. */
    new_registration_after: string | null;
    /** Always empty. */
    issues: string[];
}
export function income_tax_election_readiness(tin: string, year: number): IncomeTaxElectionReadiness;
/** An individual's income type from `effective_from` (YYYY-MM-DD): the year facts' income type of that date's year, and of every later year that has a record without one. */
export function confirm_income_registration(tin: string, income_type: IndividualIncomeType, effective_from: string): boolean;
export type Fact = "birth_date" | "tax_classification" | "income_tax_election" | "eopt_tier"
    | "business_start_date" | "line_of_business" | "is_government_withholding_entity" | "atc_codes";
export interface YearFactsView {
    tin: string;
    year: number;
    facts: {
        tax_classification: "PurelyCompensation" | "SelfEmployed" | "MixedIncome" | "Corporation" | "CooperativeExempt" | "CooperativeTaxable" | "CooperativeMixed" | "EstateOrTrust" | null;
        income_tax_election: "EightPercent" | "GraduatedUnspecified" | "GraduatedOsd" | "GraduatedItemized" | null;
        eopt_tier: "Micro" | "Small" | "Medium" | "Large" | null;
        /** YYYY-MM-DD */
        business_start_date: string | null;
        line_of_business: string | null;
        is_government_withholding_entity: boolean | null;
        atc_codes: string[];
    };
    /** Which row holds each fact: the head office or this branch. */
    owner: Record<Exclude<Fact, "birth_date">, "head_office" | "branch">;
    /** Form codes on this branch's list for the year that read each fact. Empty list: not in use. */
    used_by: Record<Fact, string[]>;
    /** Facts in use that are not set. */
    not_set: Fact[];
    /** The 8% or graduated choice cannot change: a return carrying it was filed. */
    election_locked: boolean;
    /** Where the year's election was made, e.g. "2551Q Q1" or "Tax profile"; null when none is set. */
    election_source: string | null;
}
export function year_facts(tin: string, year: number): YearFactsView;
/** Sets only the keys present in `patch` (null clears). Head-office facts are written to the head office's record whichever branch `tin` names. Refuses a change to a locked election. */
export function set_year_facts(tin: string, year: number, patch: Partial<YearFactsView["facts"]>): YearFactsView;
export interface TaxTypeChip { type: string; label: string; forms: string[]; }
/** The chips: the tax types the year's forms list gives. */
export function tax_types_for_year(tin: string, year: number): TaxTypeChip[];
/** Groups of two or more annual income tax returns among `codes` that stand for one another (1700, 1701, 1701A, 1701MS; 1702, 1702RT, 1702EX, 1702MX): a taxpayer files one of a group for a year. The forms list keeps whatever the user picks; the page only warns. */
export function annual_return_conflicts(codes: string[]): string[][];
export interface RdoOption { code: string; description: string; }
export function list_rdos(): RdoOption[];
export function list_zip_codes(): string[];

export type InboxAuthMethod = "AppPassword" | "GoogleOAuth";
export interface InboxState {
    tin: string;
    /** Mailbox the poller keys on: imap_email, else the branch email. */
    inbox_email: string;
    auth_method: InboxAuthMethod;
    tracking_enabled: boolean;
    /** The stored IMAP login, "" when the mailbox falls back to the branch email. */
    imap_login: string;
    imap_host: string;
    /** IMAP SSL/TLS-on-connect port. Older profiles have no stored port and report 993. */
    imap_port: number;
    /** An app password is stored — the secret itself never crosses the bridge. */
    has_app_password: boolean;
    /** A usable Google refresh token exists on the profile or the inbox row. */
    oauth_connected: boolean;
    /** This build can start Google's sign-in for mail (a client id and secret exist); false: offer the app password only. */
    google_available: boolean;
    oauth_inbox_email: string | null;
    oauth_updated_at: string | null;
    /** Tracking is on but this device has no verified credential for the stored app password. */
    verification_needed: boolean;
    /** Empty unless verification is needed; person-facing, with no mailbox address. */
    verification_message: string;
    /** Count of receipt mail skipped because it exceeded the implementation's 2 MiB safety cap; omitted in a taxpayer client session because the count is mailbox-wide. */
    skipped_too_large?: number;
    /** Count of receipt mail skipped because the mail server did not report its size; omitted in a taxpayer client session because the count is mailbox-wide. */
    skipped_size_unknown?: number;
    /** A return on this inbox, sent within the last `window_days` days, still waits for its BIR email: the inbox is checked. In a taxpayer client session only that session's TIN is counted. */
    still_pending: boolean;
    /** A return on this inbox sent more than `window_days` days ago is still Submitted: no BIR email was found and it is no longer looked for. In a taxpayer client session only that session's TIN is counted. */
    past_window: boolean;
    /** How far back the inbox is searched for the BIR's emails (bir_core::email::BIR_EMAIL_WINDOW_DAYS). */
    window_days: number;
    /** TINs sharing this inbox; in a taxpayer client session only that session's own TINs. */
    matching_tins: string[];
    /** Last run of this inbox's `bir_poll_email` job, when one exists. */
    last_check_at: string | null;
    last_check_status: string | null;
    last_check_log: string | null;
    /** A return whose filename carried its own TIN root at buwiz.com still waits for the account feed; omitted in a taxpayer client session. */
    feed_pending?: boolean;
    /** Last run of the account-wide `bir_poll_confirmations` job, when one exists; omitted in a taxpayer client session. */
    feed_last_check_at?: string | null;
    feed_last_check_status?: string | null;
    feed_last_check_log?: string | null;
}
export interface InboxCredentialsInput {
    imap_email: string;
    /** Blank means the default imap.gmail.com. */
    imap_host?: string | null;
    /** SSL/TLS-on-connect port, 993 by default. The app has no STARTTLS/plain-IMAP mode. */
    imap_port?: number | null;
    /** Omitted keeps the stored password; a string replaces it (spaces stripped). */
    app_password?: string | null;
}
export interface InboxVerifyResult { ok: boolean; message: string; state: InboxState; }
export interface AccountFeedCheckState {
    state: "signed_out" | "no_waiting_return" | "no_confirmation_address" | "rate_limited" | "failed" | "partial" | "synced";
    pages?: number;
    items?: number;
    confirmed?: number;
    missing_time?: number;
    unmatched?: number;
    retry_after_unix?: number | null;
    error?: string;
}
export interface InboxCheckResult {
    ok: boolean;
    still_pending: boolean;
    /** The inbox was searched: something was waiting for a BIR email. False: nothing was, so nothing was looked at. */
    looked: boolean;
    error: string | null;
    /** The account feed leg of this manual check; omitted in a taxpayer client session. */
    feed?: AccountFeedCheckState;
    state: InboxState;
}
export function inbox_state(tin: string): InboxState;
/** Stores App Password credentials on the profile in this device's local database; tracking stays off until Verify succeeds. */
export function set_inbox_app_password(tin: string, input: InboxCredentialsInput): InboxState;
export function set_inbox_tracking(tin: string, enabled: boolean): InboxState;
/** Clears the Google grant for this inbox across every profile sharing it. */
export function disconnect_inbox_oauth(tin: string): InboxState;
/** Runs the browser OAuth flow, then persists the grant to the shared inbox row. */
export function connect_inbox_oauth(tin: string): Promise<InboxState>;
/** Real IMAP login probe: success turns tracking on, failure turns it off. */
export function test_inbox_connection(tin: string): Promise<InboxVerifyResult>;
/** Runs the cron-side fetch→confirm poll for this inbox once, updating its job row. */
export function check_inbox_now(tin: string): Promise<InboxCheckResult>;
/** Standing OK for an assistant to file one form for this branch. The Queue button does not use it. */
export interface SendGrant { tin: string; form: string; granted_at: string; }
export function list_send_grants(tin: string): SendGrant[];
/** One details field the account sync marked: a merge the account won (the device's dropped value can be put back), or a value the account refuses. */
export interface DetailsNoticeEntry {
    kind: string;
    dropped: string | null;
    kept: string | null;
    reason: string | null;
}
/** How one profile's details stand with the Buwiz account. */
export interface ProfileDetailsState {
    /** The account lists this TIN: its details save to the account and read back. */
    on_account: boolean;
    /** A write is queued, waiting for the drain (offline, backing off or in flight). */
    pending_write: boolean;
    /** Merge and refusal notices keyed by field, each until seen. */
    notice: Record<string, DetailsNoticeEntry>;
}
export function profile_details_state(tin: string): ProfileDetailsState;
/** The person opened the profile: the notice has been seen. */
export function profile_details_notice_seen(tin: string): ProfileDetailsState;
/** One tap puts the device's dropped value back for a merged field and queues its write. */
export function profile_details_merge_apply(tin: string, field: string): ProfileDetailsState;
export function grant_send(tin: string, form: string): SendGrant;
export function revoke_send(tin: string, form: string): void;
/** Where a TIN stands on the Buwiz account: "activated" is lifecycle-ready, "pending" waits for Buwiz (in review or paused), "fix" has a step on the account site (`action_url`), "not_activated" is a tax profile on this device whose TIN and branch the account does not have. `can_send` says whether Queue may go now. */
export type TinState = "activated" | "pending" | "fix" | "not_activated";
export interface TinStatusRow {
    /** The account server's row id; null for a local not_activated row. */
    profile_id: string | null;
    /** 9 digits. */
    tin_root: string;
    /** 5 digits. */
    branch: string;
    state: TinState;
    /** The server's exact lifecycle status (`approved`, `unverified`, `pending`, `needs_fix`, `paused`, `rejected` or a newer word); null for a local not_activated row. */
    server_status: string | null;
    /** The server's line for the row; null for "not_activated". */
    message: string | null;
    /** The row's Verify or Fix page, only on the account site and only for "fix"; open it as it is. */
    action_url: string | null;
    /** A test TIN: its sends are dry runs, never sent to the BIR. */
    test_only: boolean;
    /** Whether the account server says this row may send now. Queue reads this answer, not the lifecycle state. */
    can_send: boolean;
    /** Another account holds this TIN verified, as the row says. */
    owned_elsewhere: boolean;
    /** The live share on this row, or null. */
    shared: { role: string; since: number | null } | null;
    /** The row's latest Ask-to-file request, or null. */
    access_request: { state: string; asked_at: number | null; answered_at: number | null } | null;
    /** The sharing state the gate and screens use. `full` is role file with can_send true; `held` is role file with can_send false. */
    share: "none" | "can_ask" | "asked" | "declined" | "view" | "full" | "held" | "ended";
    /** When a declined row may be asked again, in seconds since the epoch. */
    ask_again_at: number | null;
    /** The sharing sentence Queue uses for view, held or ended rows; null otherwise. */
    share_note: string | null;
    /** Answered from an earlier read (offline, or the server asked to wait). */
    stale: boolean;
    /** When the list was read, in seconds since the epoch. */
    fetched_at: number;
}
/** The account's TINs, then a "not_activated" row for each tax profile branch on this device the account lacks: those only when the list is complete. */
export interface TinStatusList {
    rows: TinStatusRow[];
    /** The server listed every state: a TIN missing from it is not on the account. */
    complete: boolean;
    stale: boolean;
    fetched_at: number;
    /** This answer changed the room's synced account profiles or details. The shell drops its cached taxpayer reads then. */
    sync_changed: boolean;
    /** Why the server rows could not be written into this room, or null when they could (or were stale and not written). */
    sync_error: string | null;
}
/** The account's TINs, from memory when the last read is younger than `max_age` seconds (screens 60, Queue 0). Never on a timer. Throws the reason when there is no list (signed out, offline with no list, the server's refusal). */
export function account_tins(max_age: number): Promise<TinStatusList>;
/** "Activate this TIN to send": adds the tax profile's TIN and branch (14 digits) to the account as not verified, with the profile's kind and registered name. Only from an explicit activate or verify choice, never as a side effect of a plain profile creation. The added row (null when the answer could not be read), or throws the refusal's sentence; after one saying the account already holds the TIN, the next account_tins asks the server. */
export function activate_tin(tin_full: string): Promise<TinStatusRow | null>;
export interface VerificationPaperInput {
    kind: string;
    filename: string;
    content_type: string;
    /** Standard base64 of the photo or PDF bytes. They stay in memory only. */
    data_base64: string;
}
export interface VerificationInput {
    /** The account row made by the desktop's phone hand-off, when there is one. */
    profile_id?: string | null;
    /** The form's registered name. A hand-off can be made before the local profile exists; create-and-verify ignores this and uses the created profile's own name. */
    registered_name?: string;
    /** Personal TIN verification unless true; an individual with Form 2303 chooses true. */
    business?: boolean;
    papers?: VerificationPaperInput[];
}
export interface VerificationDocument {
    kind: string;
    filename: string;
    content_type: string;
    size_bytes: number;
    sha256: string | null;
}
export interface VerificationFixReason {
    code: string;
    label: string;
    message: string;
}
export interface VerificationProfile {
    profile_id: string;
    tin_root: string;
    branch: string;
    state: TinState;
    status: string;
    message: string | null;
    required: string[];
    required_if_company: string[];
    documents: VerificationDocument[];
    fix_reasons: VerificationFixReason[];
    fix_note: string | null;
}
export interface VerificationHandoff {
    url: string | null;
    state: string | null;
    expires_at: number | null;
    received: string[];
}
export interface VerificationProfileReplacement {
    /** The old account row was deleted. */
    deleted: boolean;
    /** The replacement row's id when it was made; null when deletion failed or the replacement create did. */
    profile_id: string | null;
    /** The row could not be deleted through the API: remove it on My TINs, then switch again. */
    needs_website: boolean;
    my_tins_url: string | null;
    /** The server's sentence, or the local failure sentence. */
    error: string | null;
}
export interface AccountInvite {
    id: string;
    tin_masked: string;
    registered_name: string;
    role: string;
    inviter_email: string;
    created_at: number;
    expires_at: number;
}
export interface AccountInviteList {
    /** The readable open invites. */
    invites: AccountInvite[];
    /** Rows the server sent that this app could not read. */
    unreadable_count: number;
    /** The sentence the invites screen shows when unreadable rows were left out; null when every row read. */
    unreadable_notice: string | null;
}
/** Create the account row when needed, add every paper, send it for review and answer the row's detailed verification state. The profile itself has already been created locally; a failure never removes it. Throws the server's sentence. */
export function create_verify_tin(tin_full: string, input: VerificationInput): Promise<VerificationProfile>;
/** Delete the account row named by input.profile_id and add it again with input's employee/business kind. 404, 405 and 409 deletion answers are a My TINs website fallback, never an unhandled error. */
export function replace_verification_profile(tin_full: string, input: VerificationInput): Promise<VerificationProfileReplacement>;
/** Open sharing invites addressed to this account. A practice account answers as an empty list, never an error. Rows that cannot be read are counted so the screen says some invites could not be read. */
export function account_invites(): Promise<AccountInviteList>;
export interface TinShareRequest {
    id: string;
    tax_profile_id: string;
    state: string;
    asked_at: number;
    answered_at: number | null;
}
export interface AskToFileResult {
    state_changed: boolean;
    request: TinShareRequest | null;
}
export interface AccountAccessRequest {
    id: string;
    requester_email: string;
    tax_profile_id: string;
    tin_masked: string;
    state: string;
    asked_at: number;
    /** The one own row whose digits match the masked TIN, or null when none or more than one matches. */
    tin_root: string | null;
    branch: string | null;
    registered_name: string | null;
}
export interface AccountAccessRequestList { requests: AccountAccessRequest[]; }
/** Ask the owner of this account row for filing access, then read the TIN list fresh. */
export function ask_to_file(profile_id: string): Promise<AskToFileResult>;
/** Open Ask-to-file requests on the signed-in account's own rows. */
export function account_access_requests(): Promise<AccountAccessRequestList>;
/** Answer one open Ask-to-file request. */
export function answer_access_request(id: string, answer: "decline" | "view" | "file"): Promise<TinShareRequest>;
/** Test-only loopback sharing control; production has no such route. */
export function test_sharing(tin: string, act: string, value: string): Promise<null>;
/** Read one tax profile's detailed verification state. Throws the server's sentence. */
export function verification_profile(profile_id: string): Promise<VerificationProfile>;
/** Test-only mock-server state move for UI proof; refuses outside EBIR_TEST_ENV. */
export function test_set_verification_state(profile_id: string, state: string, message: string): Promise<VerificationProfile>;
/** Remove one draft paper. On pending and needs-fix rows a required paper is refused with the server's sentence. */
export function delete_verification_paper(profile_id: string, kind: string): Promise<null>;
/** Create the desktop-to-phone hand-off for this TIN, creating the account row first when this TIN does not have one yet. */
export function create_verification_handoff(tin_full: string, input: VerificationInput & { kinds?: string[] }): Promise<{ profile_id: string; handoff: VerificationHandoff }>;
/** Poll only this call while the QR is shown. It has the server's hand-off rate limit. */
export function poll_verification_handoff(profile_id: string): Promise<VerificationHandoff>;
/** Test-only loopback phone upload through a hand-off link; refuses outside EBIR_TEST_ENV and non-loopback links. */
export function test_handoff_upload(url: string, kind: string, content_type: string, data_base64: string): Promise<null>;
/** SVG markup of the QR for text, rendered in Rust because the kit has no QR generator. */
export function verification_qr_svg(text: string): string;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("list_taxpayers", |_| list_taxpayers())
        .function("get_taxpayer", get_taxpayer)
        .function("create_taxpayer", create_taxpayer)
        .function("update_taxpayer", update_taxpayer)
        .function("move_taxpayer_tin", move_taxpayer_tin)
        .function("create_branch", create_branch)
        .function("update_branch", update_branch)
        .function("move_branch_code", move_branch_code)
        .function("suggest_next_branch_code", suggest_next_branch_code)
        .function("tax_year_bounds", |_| tax_year_bounds_fn())
        .function("list_tax_years", list_tax_years)
        .function("add_tax_year", add_tax_year)
        .function("yearly_forms", yearly_forms)
        .function("set_yearly_forms", set_yearly_forms)
        .function("list_setups", list_setups)
        .function("apply_setup", apply_setup)
        .function("save_setup", save_setup)
        .function("delete_setup", delete_setup)
        .function("copy_setup_from", copy_setup_from)
        .function("list_form_templates", list_form_templates)
        .function("create_template_from_latest", create_template_from_latest)
        .function("create_template_from_return", create_template_from_return)
        .function("delete_form_template", delete_form_template)
        .function("template_stops", template_stops)
        .function("set_template_stop", set_template_stop)
        .function("record_income_tax_election", record_income_tax_election)
        .function(
            "income_tax_election_readiness",
            income_tax_election_readiness,
        )
        .function("confirm_income_registration", confirm_income_registration)
        .function("year_facts", year_facts)
        .function("set_year_facts", set_year_facts)
        .function("tax_types_for_year", tax_types_for_year)
        .function("annual_return_conflicts", annual_return_conflicts)
        .function("list_rdos", |_| list_rdos())
        .function("list_zip_codes", |_| list_zip_codes())
        .function("inbox_state", inbox_state)
        .function("set_inbox_app_password", set_inbox_app_password)
        .function("set_inbox_tracking", set_inbox_tracking)
        .function("disconnect_inbox_oauth", disconnect_inbox_oauth)
        .async_function("connect_inbox_oauth", connect_inbox_oauth)
        .async_function("test_inbox_connection", test_inbox_connection)
        .async_function("check_inbox_now", check_inbox_now)
        .function("list_send_grants", list_send_grants)
        .function("grant_send", grant_send)
        .function("revoke_send", revoke_send)
        .async_function("account_tins", account_tins)
        .async_function("activate_tin", activate_tin)
        .async_function("create_verify_tin", create_verify_tin)
        .async_function("replace_verification_profile", replace_verification_profile)
        .async_function("account_invites", account_invites)
        .async_function("ask_to_file", ask_to_file)
        .async_function("account_access_requests", account_access_requests)
        .async_function("answer_access_request", answer_access_request)
        .async_function("test_sharing", test_sharing)
        .async_function("verification_profile", verification_profile)
        .async_function("test_set_verification_state", test_set_verification_state)
        .async_function("delete_verification_paper", delete_verification_paper)
        .async_function("create_verification_handoff", create_verification_handoff)
        .async_function("poll_verification_handoff", poll_verification_handoff)
        .async_function("test_handoff_upload", test_handoff_upload)
        .function("verification_qr_svg", verification_qr_svg)
        .function("profile_details_state", profile_details_state)
        .function("profile_details_notice_seen", profile_details_notice_seen)
        .function("profile_details_merge_apply", profile_details_merge_apply)
}

// ---------- reference lists ----------

fn list_rdos() -> HostResult {
    Ok(HostValue::Array(
        bir_core::reference::get_all_rdos()
            .into_iter()
            .map(|rdo| {
                HostObject::new()
                    .field("code", rdo.code)
                    .field("description", rdo.description)
                    .into()
            })
            .collect(),
    ))
}

/// Each entry reads "1000 - Manila CPO - Ermita": the code, then the place.
fn list_zip_codes() -> HostResult {
    Ok(strings(bir_core::reference::get_all_zipcodes()))
}

// ---------- conversion helpers ----------

fn host_error(error: TaxProfileError) -> HostError {
    HostError::new(error.to_string())
}

fn strings(values: impl IntoIterator<Item = String>) -> HostValue {
    HostValue::Array(values.into_iter().map(HostValue::Str).collect())
}

fn field_name(field: BranchField) -> String {
    match serde_json::to_value(field) {
        Ok(Value::String(name)) => name,
        _ => format!("{field:?}"),
    }
}

fn parse_field(name: &str) -> Result<BranchField, HostError> {
    serde_json::from_value(Value::String(name.to_string()))
        .map_err(|_| HostError::new(format!("`{name}` is not a branch field")))
}

fn year_argument(arguments: &HostArguments, index: usize) -> Result<u16, HostError> {
    let year = arguments.integer(index)?;
    u16::try_from(year).map_err(|_| HostError::new(format!("{year} is not a tax year")))
}

fn object_argument(arguments: &HostArguments, index: usize) -> Result<Value, HostError> {
    match to_json(arguments.value(index)?) {
        value @ Value::Object(_) => Ok(value),
        _ => Err(HostError::new(format!(
            "argument {} must be an object",
            index + 1
        ))),
    }
}

fn optional_string(value: &Value, key: &str) -> Result<Option<String>, HostError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(HostError::new(format!("`{key}` must be a string"))),
    }
}

fn optional_port(value: &Value, key: &str) -> Result<Option<u16>, HostError> {
    let number = match value.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::String(text)) => text.trim().parse::<u64>().ok(),
        Some(_) => None,
    };
    let Some(number) = number else {
        return Err(HostError::new(format!("`{key}` must be a TCP port number")));
    };
    if number == 143 {
        return Err(HostError::new(
            "use the provider's SSL/TLS port (usually 993); this app has no plain-IMAP or STARTTLS mode",
        ));
    }
    if !(1..=65535).contains(&number) {
        return Err(HostError::new(format!(
            "`{key}` must be between 1 and 65535"
        )));
    }
    Ok(Some(number as u16))
}

fn taxpayer_type(value: &Value, key: &str) -> Result<Option<TaxpayerType>, HostError> {
    optional_string(value, key)?
        .map(|raw| {
            serde_json::from_value(Value::String(raw.clone()))
                .map_err(|_| HostError::new(format!("`{raw}` is not a taxpayer type")))
        })
        .transpose()
}

/// `{field: "value" | null}`: a string overrides, null inherits.
fn field_settings(value: &Value) -> Result<BTreeMap<BranchField, FieldSetting>, HostError> {
    let Some(fields) = value.get("fields").filter(|fields| !fields.is_null()) else {
        return Ok(BTreeMap::new());
    };
    let fields = fields
        .as_object()
        .ok_or_else(|| HostError::new("`fields` must be an object"))?;
    fields
        .iter()
        .map(|(name, setting)| {
            let setting = match setting {
                Value::Null => FieldSetting::Inherit,
                Value::String(text) => FieldSetting::Override(text.clone()),
                _ => {
                    return Err(HostError::new(format!(
                        "`{name}` must be a string, or null to use the head office's value"
                    )));
                }
            };
            Ok((parse_field(name)?, setting))
        })
        .collect()
}

fn branch_record(branch: &ResolvedBranch) -> HostValue {
    let mut facts = HostObject::new();
    let mut inherited = Vec::new();
    for field in BranchField::ALL {
        facts = facts.field(field_name(field), branch.value(field));
        if branch
            .facts
            .get(&field)
            .is_some_and(|resolved| resolved.inherited)
        {
            inherited.push(field_name(field));
        }
    }
    HostObject::new()
        .field("tin", branch.tin.as_str())
        .field(
            "tin_display",
            format!(
                "{}-{}",
                format_tin_root(&branch.tin_root),
                branch.branch_code
            ),
        )
        .field("tin_root", branch.tin_root.as_str())
        .field("code", branch.branch_code.as_str())
        .field("name", branch.name.as_str())
        .field("is_head_office", branch.is_head_office)
        .field(
            "confirmation_email",
            branch
                .confirmation_email
                .clone()
                .map_or(HostValue::Null, HostValue::Str),
        )
        .field(
            "copy",
            branch
                .copy
                .as_ref()
                .map(|copy| crate::bir_module::json(copy.wire_json()))
                .unwrap_or(HostValue::Null),
        )
        .field(
            "copy_my_tins_url",
            if branch.copy.is_some() {
                my_tins_url().map_or(HostValue::Null, HostValue::Str)
            } else {
                HostValue::Null
            },
        )
        .field("facts", facts)
        .field("inherited", strings(inherited))
        .into()
}

fn taxpayer_record(entry: &TaxpayerWithBranches) -> HostValue {
    let taxpayer = &entry.taxpayer;
    HostObject::new()
        .field("tin_root", taxpayer.tin_root.as_str())
        .field("tin_display", format_tin_root(&taxpayer.tin_root))
        .field("name", taxpayer.name.as_str())
        .field(
            "taxpayer_type",
            field_string(serde_json::to_value(&taxpayer.taxpayer_type).ok()),
        )
        .field("taxpayer_type_confirmed", taxpayer.taxpayer_type_confirmed)
        .field(
            "birth_date",
            taxpayer
                .birth_date
                .map_or(HostValue::Null, |date| HostValue::Str(date.to_string())),
        )
        .field(
            "needs_grouping_review",
            taxpayer
                .grouping_review
                .as_ref()
                .is_some_and(|review| review.needs_review()),
        )
        .field("archived", taxpayer.archived)
        .field(
            "branches",
            HostValue::Array(entry.branches.iter().map(branch_record).collect()),
        )
        .into()
}

fn field_string(value: Option<Value>) -> String {
    match value {
        Some(Value::String(text)) => text,
        _ => String::new(),
    }
}

/// One template on the Templates tab: how many answers it pins
/// (`answers_kept`) and how many "Stop here" switches are on (`marked`).
fn template_record(template: &FormTemplate) -> HostValue {
    HostObject::new()
        .field("form_code", template.form_code.as_str())
        .field("updated_at", template.updated_at.as_str())
        .field("answers_kept", template.pinned().len() as f64)
        .field("marked", template.stops_on() as f64)
        .field("source", template.source.to_db())
        .into()
}

fn load_taxpayer(db: &Database, tin_root: &str) -> Result<TaxpayerWithBranches, HostError> {
    db.get_taxpayer(tin_root)
        .map_err(host_error)?
        .ok_or_else(|| HostError::new(format!("No taxpayer with TIN {tin_root}")))
}

// ---------- taxpayers ----------

/// Polled with every page's reads (Home's taxpayer rows), so it does not
/// wait on the submission worker: every query under it is a SELECT.
fn list_taxpayers() -> HostResult {
    with_reader(|db| {
        let taxpayers = db.list_taxpayers().map_err(host_error)?;
        Ok(HostValue::Array(
            taxpayers.iter().map(taxpayer_record).collect(),
        ))
    })
}

fn get_taxpayer(arguments: &HostArguments) -> HostResult {
    let tin_root = arguments.string(0)?;
    with_database(|db| {
        Ok(db
            .get_taxpayer(tin_root)
            .map_err(host_error)?
            .as_ref()
            .map_or(HostValue::Null, taxpayer_record))
    })
}

fn list_send_grants(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    with_database(|db| {
        let grants = db
            .list_send_grants()
            .map_err(|error| HostError::new(error.to_string()))?;
        let digits: String = tin.chars().filter(|c| c.is_ascii_digit()).collect();
        let matched: Vec<serde_json::Value> = grants
            .into_iter()
            .filter(|grant| grant.tin == digits)
            .map(|grant| {
                serde_json::json!({
                    "tin": grant.tin,
                    "form": grant.form,
                    "granted_at": grant.granted_at,
                })
            })
            .collect();
        crate::bir_module::serialize(&matched)
    })
}

fn grant_send(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form = arguments.string(1)?.to_owned();
    with_database(|db| {
        let grant = db
            .grant_send(&tin, &form)
            .map_err(|error| HostError::new(error.to_string()))?;
        crate::bir_module::serialize(&serde_json::json!({
            "tin": grant.tin,
            "form": grant.form,
            "granted_at": grant.granted_at,
        }))
    })
}

fn revoke_send(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?.to_owned();
    let form = arguments.string(1)?.to_owned();
    with_database(|db| {
        db.revoke_send(&tin, &form)
            .map_err(|error| HostError::new(error.to_string()))?;
        Ok(HostValue::Null)
    })
}

/// The official TIN check digit at the two places a person types a TIN
/// root in: a taxpayer's creation and the correction of its TIN. The same
/// check the form pages run (`official_tin_check_code`), with the dev-mode
/// escape they use. It catches misread and transposed digits, not every
/// mistake — a permutation that keeps the digit valid passes it.
///
/// The sentence is deliberately not the form pages' "You have entered an
/// incorrect TIN" (the official program's own alert, kept there because the
/// form pages mirror the official program). Here the filer is not inside a
/// form: what they need is what to do next, so the sentence says it.
fn reject_wrong_check_digit(tin_root: &str) -> Result<(), HostError> {
    // Normalized by the store's own rule (`parse_tin_root` drops dashes and
    // spaces): a wrong digit is refused however it was spaced. What is not
    // nine digits even then is the store's own error — "A TIN root is
    // exactly 9 digits" — which says it more precisely; there is no digit
    // to check. The reserved admin root fails the digit too, but its own
    // refusal says why more precisely; leave it to the store.
    let root = match bir_core::tax_profile::parse_tin_root(tin_root) {
        Ok(root) => root,
        Err(_) => return Ok(()),
    };
    if root == "000000000"
        || bir_core::validation::relaxed_dev_mode()
        || bir_core::validation::official_tin_check_code(&root) == 0
    {
        return Ok(());
    }
    Err(HostError::new(format!(
        "TIN {} fails the official check digit. Compare each digit with the registration and type it again.",
        bir_core::tax_profile::format_tin_root(&root)
    )))
}

fn create_taxpayer(arguments: &HostArguments) -> HostResult {
    // Fail closed before input validation: a client never learns whether a
    // would-be profile's fields were otherwise valid.
    with_database(crate::client_session::ensure_profile_creation_allowed)?;
    let input = object_argument(arguments, 0)?;
    let head = input.get("head_office").cloned().unwrap_or(Value::Null);
    let fact = |key: &str| -> Result<String, HostError> {
        Ok(optional_string(&head, key)?.unwrap_or_default())
    };
    let birth_date = optional_string(&input, "birth_date")?
        .filter(|raw| !raw.is_empty())
        .map(|raw| {
            raw.parse()
                .map_err(|_| HostError::new(format!("`{raw}` is not a date (YYYY-MM-DD)")))
        })
        .transpose()?;
    let tin_root = optional_string(&input, "tin_root")?.unwrap_or_default();
    reject_wrong_check_digit(&tin_root)?;
    let new = NewTaxpayer {
        tin_root,
        name: optional_string(&input, "name")?.unwrap_or_default(),
        taxpayer_type: taxpayer_type(&input, "taxpayer_type")?.unwrap_or_default(),
        birth_date,
        head_office: BranchFacts {
            rdo_code: fact("rdo_code")?,
            registered_address: fact("registered_address")?,
            zip_code: fact("zip_code")?,
            phone: fact("phone")?,
            email: fact("email")?,
        },
    };
    let result = with_database(|db| {
        let created = db.create_taxpayer(new).map_err(host_error)?;
        let queued =
            bir_core::account_details_sync::enqueue_root_after_save(db, &created.taxpayer.tin_root)
                .unwrap_or(0)
                > 0;
        Ok((taxpayer_record(&created), queued))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

fn update_taxpayer(arguments: &HostArguments) -> HostResult {
    let tin_root = arguments.string(0)?;
    let input = object_argument(arguments, 1)?;
    let birth_date = match input.get("birth_date") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(raw)) if raw.trim().is_empty() => Some(None),
        Some(Value::String(raw)) => {
            Some(Some(raw.trim().parse().map_err(|_| {
                HostError::new(format!("`{raw}` is not a date (YYYY-MM-DD)"))
            })?))
        }
        Some(_) => return Err(HostError::new("`birth_date` must be a string or null")),
    };
    let update = TaxpayerUpdate {
        name: optional_string(&input, "name")?,
        taxpayer_type: taxpayer_type(&input, "taxpayer_type")?,
        birth_date,
    };
    let result = with_database(|db| {
        let updated = db.update_taxpayer(tin_root, update).map_err(host_error)?;
        let queued = bir_core::account_details_sync::enqueue_root_after_save(db, &updated.tin_root)
            .unwrap_or(0)
            > 0;
        Ok((
            taxpayer_record(&load_taxpayer(db, &updated.tin_root)?),
            queued,
        ))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

fn move_taxpayer_tin(arguments: &HostArguments) -> HostResult {
    let old_root = arguments.string(0)?;
    let new_root = arguments.string(1)?;
    reject_wrong_check_digit(new_root)?;
    with_database(|db| {
        let moved = db
            .move_taxpayer_tin(old_root, new_root)
            .map_err(host_error)?;
        // The solo owner is the admin: its new root stays the admin root.
        let old = bir_core::tax_profile::parse_tin_root(old_root).map_err(host_error)?;
        if db.get_setting("access_mode").ok().flatten().as_deref() == Some("solo")
            && db.get_setting("admin_tin_root").ok().flatten().as_deref() == Some(old.as_str())
        {
            db.set_setting("admin_tin_root", &moved.taxpayer.tin_root)
                .map_err(|error| HostError::new(error.to_string()))?;
        }
        Ok(taxpayer_record(&moved))
    })
}

// ---------- branches ----------

fn create_branch(arguments: &HostArguments) -> HostResult {
    let tin_root = arguments.string(0)?;
    let input = object_argument(arguments, 1)?;
    let new = NewBranch {
        branch_code: optional_string(&input, "branch_code")?.unwrap_or_default(),
        name: optional_string(&input, "name")?.unwrap_or_default(),
        fields: field_settings(&input)?,
    };
    let result = with_database(|db| {
        crate::client_session::ensure_profile_creation_allowed(db)?;
        let branch = db.create_branch(tin_root, new).map_err(host_error)?;
        let queued =
            bir_core::account_details_sync::enqueue_after_save(db, &branch.tin).unwrap_or(false);
        Ok((branch_record(&branch), queued))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

fn update_branch(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let input = object_argument(arguments, 1)?;
    let update = BranchUpdate {
        name: optional_string(&input, "name")?,
        fields: field_settings(&input)?,
    };
    let result = with_database(|db| {
        let branch = db.update_branch(tin, update).map_err(host_error)?;
        let queued =
            bir_core::account_details_sync::enqueue_after_save(db, &branch.tin).unwrap_or(false);
        Ok((branch_record(&branch), queued))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

fn move_branch_code(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let new_code = arguments.string(1)?;
    with_database(|db| {
        let branch = db.move_branch_code(tin, new_code).map_err(host_error)?;
        Ok(branch_record(&branch))
    })
}

fn suggest_next_branch_code(arguments: &HostArguments) -> HostResult {
    let tin_root = arguments.string(0)?;
    with_database(|db| {
        db.suggest_next_branch_code(tin_root)
            .map(HostValue::Str)
            .map_err(host_error)
    })
}

// ---------- tax years and yearly forms ----------

fn tax_year_bounds_fn() -> HostResult {
    let (min, max) = tax_year_bounds();
    Ok(HostObject::new()
        .field("min", f64::from(min))
        .field("max", f64::from(max))
        .into())
}

fn list_tax_years(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_database(|db| {
        let years = db.list_tax_years(tin).map_err(host_error)?;
        Ok(HostValue::Array(
            years
                .into_iter()
                .map(|year| HostValue::Number(f64::from(year)))
                .collect(),
        ))
    })
}

fn add_tax_year(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let copy_forms = arguments.boolean(2)?;
    with_database(|db| {
        let added = db.add_tax_year(tin, year, copy_forms).map_err(host_error)?;
        Ok(HostObject::new()
            .field("year", f64::from(added.year))
            .field(
                "copied_from",
                added
                    .copied_from
                    .map_or(HostValue::Null, |year| HostValue::Number(f64::from(year))),
            )
            .field("forms", strings(added.forms))
            .into())
    })
}

fn yearly_forms(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    with_database(|db| {
        db.active_form_codes_for_year(tin, year)
            .map(strings)
            .map_err(|error| HostError::new(error.to_string()))
    })
}

fn set_yearly_forms(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let codes = arguments
        .value(2)?
        .as_array()
        .ok_or_else(|| HostError::new("argument 3 must be a list of form codes"))?
        .iter()
        .map(|code| {
            code.as_str()
                .map(str::to_owned)
                .ok_or_else(|| HostError::new("every form code must be a string"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    with_database(|db| {
        let canonical = |codes: Vec<String>| -> BTreeSet<String> {
            codes.iter().map(|code| canonical_form_code(code)).collect()
        };
        let before = canonical(
            db.active_form_codes_for_year(tin, year)
                .map_err(|error| HostError::new(error.to_string()))?,
        );
        let set = db.set_yearly_forms(tin, year, &codes).map_err(host_error)?;
        let after = canonical(set.active_form_codes());
        Ok(HostObject::new()
            .field("added", strings(after.difference(&before).cloned()))
            .field("removed", strings(before.difference(&after).cloned()))
            .field("forms", strings(after))
            .into())
    })
}

// ---------- setups ----------

fn optional_flag(arguments: &HostArguments, index: usize) -> bool {
    arguments
        .get(index)
        .and_then(HostValue::as_bool)
        .unwrap_or(false)
}

fn list_setups(arguments: &HostArguments) -> HostResult {
    let raw = arguments.string(0)?;
    let taxpayer_type: TaxpayerType = serde_json::from_value(Value::String(raw.to_string()))
        .map_err(|_| HostError::new(format!("`{raw}` is not a taxpayer type")))?;
    with_reader(|db| {
        let setups = db.list_setups(&taxpayer_type).map_err(host_error)?;
        crate::bir_module::serialize(&setups)
    })
}

fn apply_setup(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let id = arguments.string(2)?;
    let replace = optional_flag(arguments, 3);
    with_database(|db| {
        let applied = db.apply_setup(tin, year, id, replace).map_err(host_error)?;
        crate::bir_module::serialize(&applied)
    })
}

fn save_setup(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let name = arguments.string(2)?;
    with_database(|db| {
        let setup = db.save_setup(tin, year, name).map_err(host_error)?;
        crate::bir_module::serialize(&setup)
    })
}

fn delete_setup(arguments: &HostArguments) -> HostResult {
    let id = arguments.string(0)?;
    with_database(|db| db.delete_setup(id).map(HostValue::Bool).map_err(host_error))
}

fn copy_setup_from(arguments: &HostArguments) -> HostResult {
    let from_tin = arguments.string(0)?;
    let to_tin = arguments.string(1)?;
    let year = year_argument(arguments, 2)?;
    let replace = optional_flag(arguments, 3);
    with_database(|db| {
        let applied = db
            .copy_setup_from(from_tin, to_tin, year, replace)
            .map_err(host_error)?;
        crate::bir_module::serialize(&applied)
    })
}

// ---------- templates ----------

fn list_form_templates(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_reader(|db| {
        let templates = db.list_form_templates(tin).map_err(host_error)?;
        Ok(HostValue::Array(
            templates.iter().map(template_record).collect(),
        ))
    })
}

fn create_template_from_latest(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let form_code = arguments.string(1)?;
    with_database(|db| {
        let template = db
            .snapshot_template_from_latest_return(tin, form_code)
            .map_err(host_error)?;
        Ok(template_record(&template))
    })
}

fn create_template_from_return(arguments: &HostArguments) -> HostResult {
    let draft_id = arguments.integer(0)?;
    with_database(|db| {
        let template = db
            .snapshot_template_from_return(draft_id)
            .map_err(host_error)?;
        Ok(template_record(&template))
    })
}

fn delete_form_template(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let form_code = arguments.string(1)?;
    with_database(|db| {
        db.delete_form_template(tin, form_code)
            .map(HostValue::Bool)
            .map_err(host_error)
    })
}

/// A box key and, for a radio item's group box, each of its radios: the
/// older page draws a radio by its own key.
fn with_radios(kind: AgentFormKind, key: &str) -> Vec<String> {
    let mut keys = vec![key.to_string()];
    if let Some(entry) = kind.definition().box_def(key) {
        keys.extend(entry.members.iter().cloned());
    }
    keys
}

/// The older page's stops record: the switches on, and the boxes that may
/// be stops, radios by their own keys too.
fn stops_record(kind: AgentFormKind, stop_edits: &BTreeMap<String, bool>) -> HostObject {
    let stops = stop_edits
        .iter()
        .filter(|(_, on)| **on)
        .flat_map(|(key, _)| with_radios(kind, key));
    let markable = carry::stoppable(kind)
        .into_iter()
        .flat_map(|key| with_radios(kind, key));
    HostObject::new()
        .field("stops", strings(stops))
        .field("markable", strings(markable))
}

fn page_kind(form_code: &str) -> Result<AgentFormKind, HostError> {
    AgentFormKind::from_code(&canonical_form_code(form_code))
        .ok_or_else(|| HostError::new(format!("No on-screen form {form_code}")))
}

fn template_stops(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let form_code = arguments.string(1)?;
    let kind = page_kind(form_code)?;
    with_reader(|db| {
        let template = db.get_form_template(tin, form_code).map_err(host_error)?;
        Ok(template.map_or(HostValue::Null, |template| {
            stops_record(kind, &template.stop_edits()).into()
        }))
    })
}

fn set_template_stop(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let form_code = arguments.string(1)?;
    let key = arguments.string(2)?;
    let on = match arguments.get(3).map(to_json) {
        None | Some(Value::Null) => None,
        Some(Value::Bool(on)) => Some(on),
        Some(other) => {
            return Err(HostError::new(format!(
                "`on` must be true, false or null, not {other}"
            )));
        }
    };
    let kind = page_kind(form_code)?;
    with_database(|db| {
        let stop_edits = db
            .set_template_stop(tin, form_code, key, on)
            .map_err(host_error)?;
        // By the keys the page draws: a radio item's switch for each radio.
        let edits = stop_edits
            .iter()
            .flat_map(|(key, on)| {
                carry::page_keys(kind, key)
                    .into_iter()
                    .map(move |page_key| (page_key, *on))
            })
            .fold(HostObject::new(), |object, (key, on)| {
                object.field(key.as_str(), on)
            });
        Ok(stops_record(kind, &stop_edits)
            .field("stop_edits", HostValue::from(edits))
            .into())
    })
}

// ---------- income-tax election ----------

/// The 2551Q page's Item 13 question: the election for the return's own
/// taxable year, written to the tax profile (bir-core checks the year is
/// one the confirmed profile may elect in). The page then re-syncs its open
/// draft with `screen_form_use_profile`.
fn record_income_tax_election(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let election = match arguments.string(2)? {
        "graduated" => IncomeTaxElection::GraduatedUnspecified,
        "eight_percent" => IncomeTaxElection::EightPercent,
        other => {
            return Err(HostError::new(format!(
                "`{other}` is not an income-tax election; use graduated or eight_percent"
            )));
        }
    };
    with_database(|db| {
        db.record_income_tax_election(tin, year, election)
            .map_err(plain_db_error)?;
        Ok(HostValue::Bool(true))
    })
}

/// A refusal in bir-core's own words: `DbError::Other` prints as
/// "Other error: …", which is no part of what the filer needs to read.
fn plain_db_error(error: bir_core::db::DbError) -> HostError {
    match error {
        bir_core::db::DbError::Other(text) => HostError::new(text),
        error => HostError::new(error.to_string()),
    }
}

/// Whether `record_income_tax_election` would accept the year, and if not
/// what the tax profile lacks (bir-core `income_tax_election_readiness`).
/// A read: the form page asks it before it offers the election.
fn income_tax_election_readiness(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    with_reader(|db| {
        let readiness = db
            .income_tax_election_readiness(tin, year)
            .map_err(plain_db_error)?;
        crate::bir_module::serialize(&readiness)
    })
}

/// An individual's income type from a date, as a new confirmed profile
/// version saved with its reviewed confirmation plan (bir-core
/// `confirm_income_registration`). The taxpayer page's Registration section.
fn confirm_income_registration(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let classification = match arguments.string(1)? {
        "PurelyCompensation" => TaxClassification::PurelyCompensation,
        "SelfEmployed" => TaxClassification::SelfEmployed,
        "MixedIncome" => TaxClassification::MixedIncome,
        other => {
            return Err(HostError::new(format!(
                "`{other}` is not an individual's income type; use PurelyCompensation, SelfEmployed or MixedIncome"
            )));
        }
    };
    let raw = arguments.string(2)?;
    let effective_from = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| HostError::new(format!("`{raw}` is not a date (YYYY-MM-DD)")))?;
    with_database(|db| {
        db.confirm_income_registration(tin, classification, effective_from)
            .map_err(plain_db_error)?;
        Ok(HostValue::Bool(true))
    })
}

// ---------- year facts ----------

fn year_facts(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    with_reader(|db| {
        let view = db.year_facts_view(tin, year).map_err(host_error)?;
        crate::bir_module::serialize(&view)
    })
}

/// Writes the year facts directly: never through the profile save.
fn set_year_facts(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    let patch = bir_core::tax_profile::YearFactsPatch::from_json(&object_argument(arguments, 2)?)
        .map_err(host_error)?;
    let touches_line_of_business = patch.line_of_business.is_some();
    let result = with_database(|db| {
        db.set_year_facts(tin, year, &patch).map_err(host_error)?;
        let view = db.year_facts_view(tin, year).map_err(host_error)?;
        let queued = touches_line_of_business
            && bir_core::account_details_sync::enqueue_after_save(db, tin).unwrap_or(false);
        crate::bir_module::serialize(&view).map(|value| (value, queued))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

fn tax_types_for_year(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let year = year_argument(arguments, 1)?;
    with_reader(|db| {
        let chips = db.tax_types_for_year(tin, year).map_err(host_error)?;
        crate::bir_module::serialize(&chips)
    })
}

/// The annual income tax returns among the given codes that stand for one
/// another. Nothing is removed from a forms list (decision 1): the Forms
/// tab shows a warning and the user decides.
fn annual_return_conflicts(arguments: &HostArguments) -> HostResult {
    let codes = arguments
        .value(0)?
        .as_array()
        .ok_or_else(|| HostError::new("argument 1 must be a list of form codes"))?
        .iter()
        .map(|code| {
            code.as_str()
                .map(canonical_form_code)
                .ok_or_else(|| HostError::new("every form code must be a string"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::bir_module::serialize(
        &bir_core::integration::validation::conflicting_annual_itr_code_groups(&codes),
    )
}

// ---------- account details writes (#1247) ----------

/// One outbox row read for the drain: the payload exactly as the PUT carries
/// it, the values without the name for the base write, and what the memory
/// needs afterwards.
struct DrainStep {
    tin: String,
    row_id: String,
    base_version: u64,
    payload: Value,
    payload_values: bir_core::account_details::DetailsValues,
    refusals: Vec<(String, String)>,
    registered_name: Option<String>,
    row_state: Option<String>,
    /// The name the payload itself carries, when a rename rides with the
    /// write: after the answer the base must remember this name, or the same
    /// rename would ride with every later write.
    sent_registered_name: Option<String>,
    /// The outbox row exactly as read: the conditional drop after an answer
    /// deletes the row only while it still holds these.
    queued_payload_json: String,
    queued_at: String,
}

/// Read the oldest pending write and build its payload. Rows whose profile
/// or account row is gone drop out here. A rename rides with the write only
/// while the row is unverified, and only when it differs from what the
/// account already has; `trade_name` is never sent.
/// How long a row waits before its next try: two seconds doubling per
/// failed attempt, capped at an hour. The clock is the row's own queue time,
/// so a fresh edit is a fresh try while a row that keeps failing backs off
/// instead of hammering every drain.
fn backoff_wait(attempts: i64) -> i64 {
    let shift = attempts.clamp(0, 9) as u32;
    2i64.saturating_mul(1i64.checked_shl(shift).unwrap_or(512))
        .min(3600)
}

fn row_backoff_ready(
    db: &Database,
    tin: &str,
    enqueued_at: &str,
    now: chrono::NaiveDateTime,
) -> bool {
    let attempts: i64 = db
        .connection()
        .query_row(
            "SELECT attempts FROM details_outbox WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if attempts == 0 {
        return true;
    }
    let Ok(queued) = chrono::NaiveDateTime::parse_from_str(enqueued_at, "%Y-%m-%d %H:%M:%S") else {
        return true;
    };
    now >= queued + chrono::Duration::seconds(backoff_wait(attempts))
}

fn drain_step_read(
    db: &Database,
    suppress_names: &std::collections::BTreeSet<String>,
) -> Result<Option<DrainStep>, HostError> {
    use bir_core::account_details as ad;
    let rows =
        ad::outbox_list(db.connection()).map_err(|error| HostError::new(error.to_string()))?;
    let now = chrono::Utc::now().naive_utc();
    for (tin, values, base_version, payload_json, enqueued_at) in rows {
        if !row_backoff_ready(db, &tin, &enqueued_at, now) {
            continue;
        }
        let memory = ad::memory_read(db.connection(), &tin)
            .map_err(|error| HostError::new(error.to_string()))?;
        let Some(memory) = memory else {
            ad::outbox_drop(db.connection(), &tin)
                .map_err(|error| HostError::new(error.to_string()))?;
            continue;
        };
        let Some(row_id) = memory.row_id.clone().filter(|id| !id.is_empty()) else {
            ad::outbox_drop(db.connection(), &tin)
                .map_err(|error| HostError::new(error.to_string()))?;
            continue;
        };
        match db.connection().query_row(
            "SELECT json_extract(data_json, '$.full_name') FROM profiles WHERE tin = ?1",
            [&tin],
            |row| row.get::<_, Option<String>>(0),
        ) {
            Ok(_) => {}
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // The profile itself is gone (deleted on this device): its write
                // is gone with it; the TIN and its details stay on the account.
                ad::outbox_drop(db.connection(), &tin)
                    .map_err(|error| HostError::new(error.to_string()))?;
                continue;
            }
            Err(error) => {
                // One unreadable profile is that row's problem, never the
                // drain's: leave its outbox row queued and continue with the
                // rows behind it.
                tracing::warn!(error = %error, "Details drain skipped an unreadable profile row");
                continue;
            }
        };
        let local_name = match bir_core::account_details_sync::local_account_name(
            db.connection(),
            &tin,
        ) {
            Ok(name) => name.unwrap_or_default(),
            Err(error) => {
                tracing::warn!(error = %error, "Details drain skipped an unreadable branch name");
                continue;
            }
        };
        let (payload_values, mut refusals) = ad::split_refusals(&values, &memory.base);
        // Refusals the account already gave this write ride inside the
        // stored payload: the bad-field swap rewrote the payload to the
        // fallback, so the split above validates clean while the typed value
        // still waits on the device. Carry them so applying the answer skips
        // exactly the fields the person has yet to correct.
        for carried in ad::carried_refusals(&payload_json) {
            if !refusals.iter().any(|(field, _)| field == &carried.0) {
                refusals.push(carried);
            }
        }
        let mut payload = ad::values_to_json(&payload_values);
        let (base_name, row_state) =
            bir_core::account_details_sync::memory_companions(db.connection(), &tin)
                .map_err(|error| HostError::new(error.to_string()))?;
        let local_name = local_name.trim().to_owned();
        let may_rename = row_state.as_deref() == Some("unverified")
            && !suppress_names.contains(&tin)
            && !local_name.is_empty()
            && base_name.as_deref() != Some(local_name.as_str());
        let sent_registered_name = may_rename.then(|| local_name.clone());
        if may_rename {
            payload["registered_name"] = Value::from(local_name);
        }
        return Ok(Some(DrainStep {
            tin,
            row_id,
            base_version,
            payload,
            payload_values,
            refusals,
            registered_name: base_name,
            row_state,
            sent_registered_name,
            queued_payload_json: payload_json,
            queued_at: enqueued_at,
        }));
    }
    Ok(None)
}

/// The writeback after a PUT answers: the memory learns what the account now
/// holds — the server's returned object, never the sent payload, so a value
/// the server dropped or normalized is agreed as the server keeps it and is
/// not written again forever — a refusal is marked, and the row drops only
/// while it is still the row that was sent. An edit saved while the PUT was
/// in flight re-queued the row with a new payload and queue time, so the
/// conditional drop keeps it and the drain's loop sends it next.
fn drain_answer_written(
    conn: &rusqlite::Connection,
    step: &DrainStep,
    answer: &bir_core::bir_submit::tins::DetailsAnswer,
) -> Result<(), bir_core::db::DbError> {
    use bir_core::account_details as ad;
    let answered = ad::values_from_json(&answer.details);
    bir_core::account_details_sync::write_memory_full(
        conn,
        &step.tin,
        &step.row_id,
        answer.version,
        &answered,
        step.sent_registered_name
            .as_deref()
            .or(step.registered_name.as_deref()),
        step.row_state.as_deref(),
    )?;
    if !step.refusals.is_empty() {
        bir_core::account_details_sync::add_refusal_notice(conn, &step.tin, &step.refusals)?;
    }
    // Where the server kept less than what went up (today's server drops an
    // empty string), the device accepts the server's object rather than
    // re-queueing the dropped value forever — but only while no edit saved
    // during the flight is still queued: that edit is a newer decision the
    // next PUT carries.
    let in_flight_edit: bool = conn
        .query_row(
            "SELECT COUNT(1) FROM details_outbox WHERE tin = ?1 AND (payload_json != ?2 OR enqueued_at != ?3)",
            rusqlite::params![step.tin, step.queued_payload_json, step.queued_at],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
        .unwrap_or(false);
    if !in_flight_edit {
        // A refused field's answer repeats the last agreed fallback the
        // payload carried — applying it over the typed value would erase
        // exactly what the refusal notice asks the person to correct. Skip
        // those fields; the answer is still recorded as agreed above.
        let refused: Vec<&str> = step
            .refusals
            .iter()
            .map(|(field, _)| field.as_str())
            .collect();
        bir_core::account_details_sync::apply_details_values_skipping(
            conn, &step.tin, &answered, &refused,
        )?;
    }
    ad::outbox_drop_if_unchanged(conn, &step.tin, &step.queued_payload_json, &step.queued_at)?;
    // A row that survived the drop carries an edit saved while this write
    // was in flight. Its payload is newer than what went up, but the version
    // it builds on is the one just answered: without the rebase the next PUT
    // would offer the stale base version and conflict for certain.
    ad::outbox_rebase(conn, &step.tin, answer.version)?;
    Ok(())
}

/// What the root last agreed with the account for the type and the birth
/// date: the head-office memory first, else the lowest branch's — the same
/// order merge_rows_for_root reads the server's rows in. A branch row's own
/// memory never speaks for the taxpayer's type.
fn root_memory_type_birth(
    conn: &rusqlite::Connection,
    tin: &str,
) -> Option<(Option<String>, Option<String>)> {
    let root = tin.get(..9).unwrap_or(tin);
    let rows: Vec<(String, String)> = conn
        .prepare(
            "SELECT tin, base_json FROM details_sync WHERE substr(tin, 1, 9) = ?1 ORDER BY tin",
        )
        .ok()?
        .query_map([root], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .ok()?
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let mut ordered = rows;
    ordered.sort_by(|a, b| {
        let a_head =
            a.0.get(9..)
                .is_some_and(bir_core::tax_profile::is_head_office_code);
        let b_head =
            b.0.get(9..)
                .is_some_and(bir_core::tax_profile::is_head_office_code);
        b_head.cmp(&a_head).then_with(|| a.0.cmp(&b.0))
    });
    for (_, base_json) in ordered {
        let Ok(value) = serde_json::from_str::<Value>(&base_json) else {
            continue;
        };
        let base = bir_core::account_details::values_from_json(&value);
        if base.taxpayer_type.is_some() || base.birth_date.is_some() {
            return Some((base.taxpayer_type, base.birth_date));
        }
    }
    None
}

/// The drain: one versioned PUT per queued profile, oldest first, never on
/// the save path. A conflict merges against the server's current object and
/// the converged write goes again; a value the server refuses is swapped for
/// the last agreed one and marked on the profile; the rate limit and the
/// network stop the drain for the next trigger to retry.
async fn drain_details_outbox(
    submitter: std::sync::Arc<Submitter>,
    room: std::sync::Arc<std::sync::Mutex<Database>>,
    epoch: u64,
    owner: Option<(String, String)>,
) {
    use bir_core::account_details as ad;
    use bir_core::bir_submit::DetailsError;
    let ignore_epoch = ignore_session_epoch_for_fixed_token_test();
    let mut suppress_names: std::collections::BTreeSet<String> = Default::default();
    let mut conflict_retries = 0u32;
    let mut bad_field_retries = 0u32;
    for _ in 0..40 {
        if !ignore_epoch && crate::session::snapshot().epoch != epoch {
            return;
        }
        let not_before = DETAILS_DRAIN_NOT_BEFORE.load(std::sync::atomic::Ordering::SeqCst);
        if not_before > 0 && chrono::Utc::now().timestamp() < not_before {
            return;
        }
        let step = {
            let room = match bir_core::lock_timing::lock(&room) {
                Ok(room) => room,
                Err(_) => return,
            };
            match drain_step_read(&room, &suppress_names) {
                Ok(Some(step)) => step,
                _ => {
                    return;
                }
            }
        };
        if !ignore_epoch {
            let now = crate::session::snapshot();
            let now_owner = now
                .owner
                .as_ref()
                .map(|owner| (owner.origin.clone(), owner.user_id.clone()));
            if now.epoch != epoch || now_owner != owner {
                return;
            }
        }
        let result = submitter
            .details_put(&step.row_id, step.base_version, &step.payload)
            .await;
        let room = match bir_core::lock_timing::lock(&room) {
            Ok(room) => room,
            Err(_) => return,
        };
        match result {
            Ok(answer) => {
                conflict_retries = 0;
                bad_field_retries = 0;
                let _ = drain_answer_written(room.connection(), &step, &answer);
            }
            Err(DetailsError::VersionConflict(version, current)) => {
                conflict_retries += 1;
                if conflict_retries > 2 {
                    return;
                }
                let server = ad::values_from_json(&current);
                // The type and the birth date are the taxpayer's, written to
                // every row: measure both against what the root last agreed
                // (the head-office memory first, else the lowest branch), as
                // merge_rows_for_root does. The server's current values stay
                // authoritative for fields this device did not change: substituting
                // the root memory here would send the old type or birth back over
                // another device's newer write.
                let root_agreed = root_memory_type_birth(room.connection(), &step.tin);
                match bir_core::account_details_sync::merge_one_row_with_type_base(
                    room.connection(),
                    &step.tin,
                    &step.row_id,
                    version,
                    &server,
                    step.registered_name.as_deref(),
                    step.row_state.as_deref(),
                    root_agreed,
                ) {
                    Ok(true) => {}
                    Ok(false) => {
                        let _ = ad::outbox_drop_if_unchanged(
                            room.connection(),
                            &step.tin,
                            &step.queued_payload_json,
                            &step.queued_at,
                        );
                    }
                    Err(_) => return,
                }
            }
            Err(DetailsError::BadField(field, reason)) => {
                // Rule drift: the client validator passed what the server
                // refuses. Carry the account's last agreed value when one
                // exists — never clear it merely because this build cannot
                // validate it — otherwise drop only that field, mark it, and
                // write again.
                bad_field_retries += 1;
                if bad_field_retries > 2 {
                    return;
                }
                if field == "registered_name" {
                    // The name is outside the swapped eight: refusing it must
                    // not loop the same payload forever. The rename leaves
                    // the write for the rest of this drain, the refusal is
                    // recorded beside the values, and the row keeps what the
                    // account can take.
                    suppress_names.insert(step.tin.clone());
                    let _ = bir_core::account_details_sync::add_refusal_notice(
                        room.connection(),
                        &step.tin,
                        &[(field, "the name stays as the account has it".to_owned())],
                    );
                    continue;
                }
                let memory = ad::memory_read(room.connection(), &step.tin).ok().flatten();
                if let Some(memory) = memory {
                    // The lock was dropped while the PUT flew: an edit saved in
                    // that window re-queued the write, and rewriting the row
                    // from the stale step would erase it. Read the row as it
                    // stands now, start from those newer values, and merge the
                    // refusal only into a field the edit did not change.
                    let current_row = room
                        .connection()
                        .query_row(
                            "SELECT payload_json, enqueued_at, base_version FROM details_outbox WHERE tin = ?1",
                            rusqlite::params![step.tin],
                            |row| {
                                Ok((
                                    row.get::<_, String>(0)?,
                                    row.get::<_, String>(1)?,
                                    row.get::<_, i64>(2)?,
                                ))
                            },
                        )
                        .ok();
                    let Some((current_json, current_at, current_base)) = current_row else {
                        // The row is gone; recreating it would resurrect a
                        // write its owner already let go. The notice is still
                        // written below.
                        let _ = bir_core::account_details_sync::add_refusal_notice(
                            room.connection(),
                            &step.tin,
                            &[(field, reason)],
                        );
                        continue;
                    };
                    let row_unchanged =
                        current_json == step.queued_payload_json && current_at == step.queued_at;
                    let current_values = if row_unchanged {
                        step.payload_values.clone()
                    } else {
                        serde_json::from_str::<Value>(&current_json)
                            .map(|json| ad::values_from_json(&json))
                            .unwrap_or_default()
                    };
                    let mut values = current_values.clone();
                    let mut field_substituted = false;
                    macro_rules! swap {
                        ($f:ident) => {
                            if field == stringify!($f) && values.$f == step.payload_values.$f {
                                values.$f =
                                    ad::refusal_fallback(stringify!($f), &values, &memory.base);
                                field_substituted = true;
                            }
                        };
                    }
                    swap!(taxpayer_type);
                    swap!(registered_address);
                    swap!(zip_code);
                    swap!(rdo_code);
                    swap!(phone);
                    swap!(email);
                    swap!(line_of_business);
                    swap!(birth_date);
                    // A refusal that swaps nothing must never re-queue the
                    // payload just refused: the same write would come back
                    // the same way until the retries run out, every drain.
                    if values != current_values {
                        // Carry the refusal — and every refusal this write
                        // already swapped for — inside the stored payload.
                        // The retry validates clean against the fallback, so
                        // without the carry applying the answer would rewrite
                        // the typed value the notice asks the person to correct.
                        // An edit that landed during the flight wrote its row
                        // without carries: the payload there holds the typed
                        // values themselves, so only this refusal is carried.
                        let mut carried = if row_unchanged {
                            ad::carried_refusals(&step.queued_payload_json)
                        } else {
                            Vec::new()
                        };
                        if field_substituted && !carried.iter().any(|(known, _)| known == &field) {
                            carried.push((field.clone(), reason.clone()));
                        }
                        let _ = ad::outbox_upsert_with_refusals(
                            room.connection(),
                            &step.tin,
                            &values,
                            current_base as u64,
                            &carried,
                        );
                    } else if row_unchanged {
                        let _ = ad::outbox_attempt(room.connection(), &step.tin);
                    }
                    let _ = bir_core::account_details_sync::add_refusal_notice(
                        room.connection(),
                        &step.tin,
                        &[(field, reason)],
                    );
                }
            }
            Err(DetailsError::NameLocked) => {
                suppress_names.insert(step.tin.clone());
            }
            Err(DetailsError::NotFound) => {
                let _ = ad::outbox_drop(room.connection(), &step.tin);
                let _ = ad::memory_drop(room.connection(), &step.tin);
            }
            Err(DetailsError::RateLimited(retry_after)) => {
                // The server's own clock: no write until its Retry-After has
                // passed, however often saves and syncs kick the drain. A
                // missing header holds the drain off for a minute.
                let wait = retry_after.unwrap_or(60).max(1);
                DETAILS_DRAIN_NOT_BEFORE.store(
                    chrono::Utc::now().timestamp() + wait,
                    std::sync::atomic::Ordering::SeqCst,
                );
                return;
            }
            Err(_) => {
                let _ = ad::outbox_attempt(room.connection(), &step.tin);
                return;
            }
        }
    }
}

/// One drain at a time, whatever the trigger count: two drains would race
/// the same outbox row into two PUTs of one version, the loser certain to
/// conflict. The flag is process-wide because the room is.
static DETAILS_DRAIN_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The instant a 429's Retry-After ends, process-wide: a drain that started
/// before it ends starts no write. Seconds since the epoch, zero for none.
static DETAILS_DRAIN_NOT_BEFORE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);

/// Kick the drain after a save queued a write. Best-effort beside the save
/// itself: a failure here never fails the edit, and the next sync retries.
fn kick_details_drain() {
    if DETAILS_DRAIN_ACTIVE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let Ok((snap, room)) = account_room_snapshot() else {
        DETAILS_DRAIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    };
    let Ok(submitter) = account_submitter() else {
        DETAILS_DRAIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    };
    let epoch = snap.epoch;
    let owner_key = snap
        .owner
        .as_ref()
        .map(|owner| (owner.origin.clone(), owner.user_id.clone()));
    // The send's owner and epoch scope the drain's token work exactly as they
    // scope an account_tins read (on_account_thread): without SEND_CONTEXT the
    // credential layer answers SignedOut on this fresh thread.
    let context = snap.owner.map(|owner| {
        bir_core::account_session::SendContext::new(
            bir_core::account_session::OwnerKey {
                origin: owner.origin,
                user_id: owner.user_id,
            },
            epoch,
        )
    });
    if crate::cloud_account::spawn_account("buwiz-details-drain", move || {
        struct ResetOnExit;
        impl Drop for ResetOnExit {
            fn drop(&mut self) {
                DETAILS_DRAIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _reset_on_exit = ResetOnExit;
        (|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| HostError::new(error.to_string()))?;
            let drain = drain_details_outbox(submitter, room, epoch, owner_key);
            if let Some(context) = context {
                runtime.block_on(bir_core::account_session::SEND_CONTEXT.scope(context, drain));
            } else {
                runtime.block_on(drain);
            }
            Ok(HostValue::Null)
        })()
    })
    .is_err()
    {
        DETAILS_DRAIN_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
        tracing::warn!("Account details drain could not start; the next sync retries");
    }
}

/// The details-sync state of one profile, as the screen draws it.
fn profile_details_state_value(db: &Database, tin: &str) -> Result<HostValue, HostError> {
    use bir_core::account_details as ad;
    let memory =
        ad::memory_read(db.connection(), tin).map_err(|error| HostError::new(error.to_string()))?;
    let on_account = memory
        .as_ref()
        .and_then(|memory| memory.row_id.as_deref())
        .is_some_and(|row_id| !row_id.is_empty());
    let pending: i64 = db
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM details_outbox WHERE tin = ?1",
            [tin],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let notice = memory
        .and_then(|memory| memory.notice)
        .filter(|notice| notice.as_object().is_some_and(|object| !object.is_empty()))
        .unwrap_or(Value::Object(serde_json::Map::new()));
    Ok(HostObject::new()
        .field("on_account", on_account)
        .field("pending_write", pending > 0)
        .field("notice", crate::bir_module::json(notice))
        .into())
}

fn profile_details_state(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let tin = arguments.string(0)?;
    with_database(|db| profile_details_state_value(db, tin))
}

fn profile_details_notice_seen(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let tin = arguments.string(0)?;
    with_database(|db| {
        bir_core::account_details::memory_notice_seen(db.connection(), tin)
            .map_err(|error| HostError::new(error.to_string()))?;
        profile_details_state_value(db, tin)
    })
}

/// One tap re-applies the dropped local value of a merged field: the value
/// becomes a fresh local change, queues its write and wins the next round.
fn profile_details_merge_apply(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let tin = arguments.string(0)?;
    let field = arguments.string(1)?;
    let result = with_database(|db| {
        let notice = bir_core::account_details::memory_read(db.connection(), tin)
            .map_err(|error| HostError::new(error.to_string()))?
            .and_then(|memory| memory.notice);
        let dropped = notice
            .as_ref()
            .and_then(|notice| notice.get(field).cloned())
            .and_then(|entry| entry.get("dropped").cloned())
            .filter(|dropped| !dropped.is_null());
        let Some(dropped) = dropped else {
            return Err(HostError::new("There is no merged value to put back."));
        };
        let text = dropped.as_str().unwrap_or_default().to_owned();
        if !bir_core::account_details_sync::apply_dropped_value(db.connection(), tin, field, &text)
            .map_err(|error| HostError::new(error.to_string()))?
        {
            return Err(HostError::new("The merged value could not be put back."));
        }
        // The field leaves the notice; the rest stay until seen.
        if let Some(mut notice) = notice.and_then(|notice| notice.as_object().cloned()) {
            notice.remove(field);
            let value = Value::Object(notice);
            bir_core::account_details::memory_notice_write(db.connection(), tin, Some(&value))
                .map_err(|error| HostError::new(error.to_string()))?;
        }
        let queued = bir_core::account_details_sync::enqueue_after_save(db, tin).unwrap_or(false);
        Ok((profile_details_state_value(db, tin)?, queued))
    })?;
    if result.1 {
        kick_details_drain();
    }
    Ok(result.0)
}

// ---------- confirmation inbox ----------

fn lock_db(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
) -> Result<std::sync::MutexGuard<'_, Database>, HostError> {
    db.lock()
        .map_err(|_| HostError::new("database lock poisoned"))
}

fn load_inbox_profile(db: &Database, tin: &str) -> Result<TaxpayerProfile, HostError> {
    db.get_profile(tin)
        .map_err(|error| HostError::new(error.to_string()))?
        .ok_or_else(|| HostError::new(format!("No taxpayer profile with TIN {tin}")))
}

/// Everything the UI needs to draw the inbox card — no secrets cross here:
/// passwords and tokens are reported as booleans only.
fn inbox_state_value(db: &Database, tin: &str) -> Result<HostValue, HostError> {
    let profile = load_inbox_profile(db, tin)?;
    let client_root = crate::client_session::client_scope(db)?;
    let client_session = client_root.is_some();
    let inbox = profile.inbox_email().to_string();
    let tokens = if inbox.is_empty() {
        None
    } else {
        db.inbox_oauth_tokens(&inbox)
            .map_err(|error| HostError::new(error.to_string()))?
    };
    let oauth_connected = profile.has_usable_oauth_refresh()
        || tokens.as_ref().is_some_and(|t| t.has_usable_refresh());
    // Waiting goes by each return's own state and send time (the inbox search's window), never the calendar year.
    let (still_pending, past_window, matching_tins) = if inbox.is_empty() {
        (false, false, Vec::new())
    } else {
        let plan = bir_core::email::plan_email_poll_for_address_scoped(
            db,
            &inbox,
            chrono::Utc::now(),
            client_root.as_deref(),
        );
        (plan.still_pending, plan.past_window, plan.matching_tins)
    };
    // "Last check" lives on the cron-side `bir_poll_email <address>` job row.
    let poll_command = format!("bir_poll_email {inbox}");
    let jobs = db.list_jobs().unwrap_or_default();
    let poll_job = jobs
        .iter()
        .filter(|job| job.command.as_deref() == Some(poll_command.as_str()))
        .max_by_key(|job| job.last_run_at.clone().unwrap_or_default())
        .cloned();
    let (feed_job, feed_pending) = if client_session {
        (None, false)
    } else {
        let feed_job = jobs
            .iter()
            .filter(|job| {
                job.command.as_deref()
                    == Some(bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
            })
            .max_by_key(|job| job.last_run_at.clone().unwrap_or_default())
            .cloned();
        let feed_pending = db
            .returns_awaiting_account_confirmation(chrono::Utc::now())
            .map(|rows| !rows.is_empty())
            .unwrap_or(false);
        (feed_job, feed_pending)
    };
    let verification_needed = profile.email_tracking_enabled
        && profile.email_auth_method == EmailAuthMethod::AppPassword
        && profile
            .imap_app_password
            .as_deref()
            .is_some_and(|password| !password.trim().is_empty())
        && !profile.has_verified_imap_app_password();
    let (skipped_too_large, skipped_size_unknown) = if client_session {
        (0, 0)
    } else {
        db.receipt_mail_skip_counts(&inbox)
            .map_err(|error| HostError::new(error.to_string()))?
    };
    let state = HostObject::new()
        .field("tin", tin)
        .field("inbox_email", inbox.clone())
        .field(
            "auth_method",
            match profile.email_auth_method {
                EmailAuthMethod::AppPassword => "AppPassword",
                EmailAuthMethod::GoogleOAuth => "GoogleOAuth",
            },
        )
        .field("tracking_enabled", profile.email_tracking_enabled)
        .field("verification_needed", verification_needed)
        .field(
            "verification_message",
            if verification_needed {
                "Verify your mailbox again to continue receipt tracking."
            } else {
                ""
            },
        )
        .field("imap_login", profile.imap_email.clone().unwrap_or_default())
        .field(
            "imap_host",
            profile
                .imap_host
                .clone()
                .unwrap_or_else(|| "imap.gmail.com".to_string()),
        )
        .field("imap_port", profile.imap_port.unwrap_or(993))
        .field(
            "has_app_password",
            profile
                .imap_app_password
                .as_deref()
                .is_some_and(|pw| !pw.trim().is_empty()),
        )
        .field("oauth_connected", oauth_connected)
        .field(
            "google_available",
            bir_core::email::google_sign_in_available(),
        )
        .field(
            "oauth_inbox_email",
            tokens
                .as_ref()
                .map(|t| t.imap_user.clone())
                .or(if oauth_connected {
                    Some(inbox.clone())
                } else {
                    None
                })
                .map_or(HostValue::Null, HostValue::Str),
        )
        .field(
            "oauth_updated_at",
            tokens
                .map(|t| t.updated_at.clone())
                .map_or(HostValue::Null, HostValue::Str),
        )
        .field("still_pending", still_pending)
        .field("past_window", past_window)
        .field("window_days", bir_core::email::BIR_EMAIL_WINDOW_DAYS)
        .field("matching_tins", strings(matching_tins))
        .field(
            "last_check_at",
            poll_job
                .as_ref()
                .and_then(|job| job.last_run_at.clone())
                .map_or(HostValue::Null, HostValue::Str),
        )
        .field(
            "last_check_status",
            poll_job
                .as_ref()
                .map(|job| job.status.clone())
                .map_or(HostValue::Null, HostValue::Str),
        )
        .field(
            "last_check_log",
            poll_job
                .and_then(|job| job.output_log)
                .map_or(HostValue::Null, HostValue::Str),
        );
    if client_session {
        Ok(state.into())
    } else {
        Ok(state
            .field("skipped_too_large", skipped_too_large)
            .field("skipped_size_unknown", skipped_size_unknown)
            .field("feed_pending", feed_pending)
            .field(
                "feed_last_check_at",
                feed_job
                    .as_ref()
                    .and_then(|job| job.last_run_at.clone())
                    .map_or(HostValue::Null, HostValue::Str),
            )
            .field(
                "feed_last_check_status",
                feed_job
                    .as_ref()
                    .map(|job| job.status.clone())
                    .map_or(HostValue::Null, HostValue::Str),
            )
            .field(
                "feed_last_check_log",
                feed_job
                    .and_then(|job| job.output_log)
                    .map_or(HostValue::Null, HostValue::Str),
            )
            .into())
    }
}

fn inbox_state(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_database(|db| inbox_state_value(db, tin))
}

fn set_inbox_app_password(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let input = object_argument(arguments, 1)?;
    let imap_email = optional_string(&input, "imap_email")?
        .map(|email| email.trim().to_string())
        .filter(|email| !email.is_empty())
        .ok_or_else(|| HostError::new("Type the inbox email, like name@example.com."))?;
    let imap_host = optional_string(&input, "imap_host")?
        .map(|host| host.trim().to_string())
        .filter(|host| !host.is_empty());
    let imap_port = optional_port(&input, "imap_port")?;
    // App passwords arrive as "abcd efgh ijkl mnop"; Google strips the spaces.
    let app_password = optional_string(&input, "app_password")?
        .map(|pw| pw.replace(' ', ""))
        .map(|pw| {
            if pw.is_empty() {
                Err(HostError::new(
                    "The app password is empty. Paste the 16-letter password from your provider.",
                ))
            } else {
                Ok(pw)
            }
        })
        .transpose()?;
    with_database(|db| {
        let mut profile = load_inbox_profile(db, tin)?;
        let stored_password = profile
            .imap_app_password
            .as_deref()
            .is_some_and(|password| !password.trim().is_empty());
        if app_password.is_none() {
            if !stored_password {
                return Err(HostError::new("Type the app password."));
            }
            let old_host = profile.imap_host.as_deref().unwrap_or("imap.gmail.com");
            let new_host = imap_host.as_deref().unwrap_or("imap.gmail.com");
            let old_port = profile.imap_port.unwrap_or(993);
            let new_port = imap_port.unwrap_or(993);
            if old_host != new_host || old_port != new_port {
                return Err(HostError::new(
                    "Type the app password again for the new server.",
                ));
            }
        }
        profile.email_auth_method = EmailAuthMethod::AppPassword;
        profile.imap_email = Some(imap_email);
        profile.imap_host = imap_host;
        profile.imap_port = imap_port;
        if let Some(password) = app_password {
            profile.imap_app_password = Some(password);
        }
        let inbox = profile.inbox_email().to_string();
        db.save_profile(profile)
            .map_err(|error| HostError::new(error.to_string()))?;
        // Choosing app-password sign-in retires the inbox's Google grant, exactly like Disconnect.
        db.disconnect_google_oauth_for_inbox(&inbox)
            .map_err(|error| HostError::new(error.to_string()))?;
        // Profiles keep their own credentials. The poll orders the credentials already stored on
        // the mailbox instead of copying this one onto a sibling, another host, or another method.
        // A return still waiting for the BIR's email is watched again through the new way in.
        bir_core::background_cron::reschedule_email_polls_for_inbox(db, &inbox);
        inbox_state_value(db, tin)
    })
}

fn set_inbox_tracking(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    let enabled = arguments.boolean(1)?;
    with_database(|db| {
        let mut profile = load_inbox_profile(db, tin)?;
        profile.email_tracking_enabled = enabled;
        let inbox = profile.inbox_email().to_string();
        db.save_profile(profile)
            .map_err(|error| HostError::new(error.to_string()))?;
        if enabled {
            bir_core::background_cron::reschedule_email_polls_for_inbox(db, &inbox);
        }
        inbox_state_value(db, tin)
    })
}

fn disconnect_inbox_oauth(arguments: &HostArguments) -> HostResult {
    let tin = arguments.string(0)?;
    with_database(|db| {
        let profile = load_inbox_profile(db, tin)?;
        let inbox = profile.inbox_email().to_string();
        if inbox.trim().is_empty() {
            return Err(HostError::new(
                "No inbox email is set, so there is nothing to disconnect.",
            ));
        }
        db.disconnect_google_oauth_for_inbox(&inbox)
            .map_err(|error| HostError::new(error.to_string()))?;
        // The grant fan-out re-saved every sibling; reload before toggling.
        let mut profile = load_inbox_profile(db, tin)?;
        profile.email_tracking_enabled = false;
        db.save_profile(profile)
            .map_err(|error| HostError::new(error.to_string()))?;
        inbox_state_value(db, tin)
    })
}

/// F4: a room thread's write runs only while the open room is still the one it started in.
/// The captured Arc outlives the room it came from, so without this check B's consent would
/// write into A's room after a switch.
fn refuse_if_room_changed(generation: Option<u64>) -> Result<(), HostError> {
    if let Some(captured) = generation
        && crate::session::snapshot()
            .room
            .map(|(_, generation, _, _)| generation)
            != Some(captured)
    {
        return Err(HostError::new(
            "the room changed while this ran; its result was dropped",
        ));
    }
    Ok(())
}

/// Persist a grant returned by `start_oauth_flow` — split out so tests drive
/// it with canned tokens (the browser leg cannot run headlessly).
#[cfg(test)]
fn persist_oauth_grant(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    tin: &str,
    email: &str,
    access_token: &str,
    refresh_token: &str,
) -> HostResult {
    persist_oauth_grant_for(db, tin, email, access_token, refresh_token, None)
}

fn persist_oauth_grant_for(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    tin: &str,
    email: &str,
    access_token: &str,
    refresh_token: &str,
    generation: Option<u64>,
) -> HostResult {
    refuse_if_room_changed(generation)?;
    let guard = lock_db(db)?;
    refuse_if_room_changed(generation)?;
    // A return still waiting for the BIR's email is watched again through the new grant, as after Verify.
    bir_core::background_cron::persist_google_grant_and_resume_polls(
        &guard,
        email,
        access_token,
        refresh_token,
        Some(tin),
    )
    .map_err(|error| HostError::new(error.to_string()))?;
    inbox_state_value(&guard, tin)
}

fn connect_inbox_oauth_run(
    tin: &str,
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    generation: Option<u64>,
) -> HostResult {
    // Blocking: browser consent + a loopback listener. Same error surface the
    // legacy Profile Manager shows ("OAuth failed: ...").
    let (email, access_token, refresh_token) = run_oauth_flow()?.map_err(|error| {
        if error
            .downcast_ref::<bir_core::email::BrowserNotOpened>()
            .is_some()
        {
            HostError::new(error.to_string())
        } else {
            HostError::new(format!("OAuth failed: {error}"))
        }
    })?;
    if refresh_token.trim().is_empty() {
        return Err(HostError::new(
            "Google did not return a refresh token. Re-authorize with consent so a new refresh token is issued.",
        ));
    }
    persist_oauth_grant_for(db, tin, &email, &access_token, &refresh_token, generation)
}

/// The browser sign-in leg: bir-core's `start_oauth_flow`, answering
/// `(email, access_token, refresh_token)`. Tests run only a fake installed
/// on this thread through [`TEST_INBOX_OAUTH`]; without one the leg refuses,
/// so no test opens a browser.
fn run_oauth_flow() -> Result<Result<(String, String, String), anyhow::Error>, HostError> {
    #[cfg(test)]
    {
        TEST_INBOX_OAUTH
            .with(|slot| slot.borrow_mut().take())
            .map(|fake| fake())
            .ok_or_else(|| HostError::new("The Google sign-in is not available in tests."))
    }
    #[cfg(not(test))]
    {
        Ok(bir_core::email::start_oauth_flow())
    }
}

/// Apply a `test_connection` verdict the way the legacy Email Settings tab
/// does: success enables tracking (and fans a rotated access token out to the
/// inbox), failure disables it.
fn apply_connection_result(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    tin: &str,
    result: Result<Option<String>, anyhow::Error>,
    generation: Option<u64>,
    tested_key: Option<String>,
) -> HostResult {
    refuse_if_room_changed(generation)?;
    let guard = lock_db(db)?;
    refuse_if_room_changed(generation)?;
    match result {
        Ok(new_access_token) => {
            if let Some(token) = new_access_token {
                let inbox = load_inbox_profile(&guard, tin)?.inbox_email().to_string();
                let _ = guard.update_inbox_oauth_access_token(&inbox, &token);
            }
            let mut profile = load_inbox_profile(&guard, tin)?;
            if let Some(key) = tested_key.as_deref()
                && !profile.mark_imap_app_password_verified(key, chrono::Utc::now())
            {
                return Ok(HostObject::new()
                    .field("ok", false)
                    .field(
                        "message",
                        "The password changed while it was being verified. Verify the new password.",
                    )
                    .field("state", inbox_state_value(&guard, tin)?)
                    .into());
            }
            profile.email_tracking_enabled = true;
            let inbox = profile.inbox_email().to_string();
            guard
                .save_profile(profile)
                .map_err(|error| HostError::new(error.to_string()))?;
            let _ = guard.resolve_alert(Some(tin), "mailbox_verification_migration_required");
            bir_core::background_cron::reschedule_email_polls_for_inbox(&guard, &inbox);
            Ok(HostObject::new()
                .field("ok", true)
                .field(
                    "message",
                    "Connection successful! Email tracking is now active.",
                )
                .field("state", inbox_state_value(&guard, tin)?)
                .into())
        }
        Err(error) => {
            tracing::warn!(
                "{}",
                bir_core::logging::redact_external_text_for_log(
                    &bir_core::email::masked_external_error_text(&error)
                )
            );
            let mut profile = load_inbox_profile(&guard, tin)?;
            let app_password_login = profile.email_auth_method == EmailAuthMethod::AppPassword;
            let probe_kind = error
                .downcast_ref::<bir_core::email::MailProbeError>()
                .map(|probe| probe.kind());
            if probe_kind == Some(bir_core::email::MailProbeFailureKind::LoginRefused) {
                profile.email_tracking_enabled = false;
                guard
                    .save_profile(profile)
                    .map_err(|error| HostError::new(error.to_string()))?;
            }
            let failure = probe_kind
                .map(|kind| kind.name().to_string())
                .unwrap_or_else(|| {
                    bir_core::email::MailProbeFailureKind::ServerNotReached
                        .name()
                        .to_string()
                });
            let remedy = if probe_kind == Some(bir_core::email::MailProbeFailureKind::LoginRefused)
            {
                if app_password_login {
                    ". Type the app password."
                } else {
                    ". Reconnect the Google account."
                }
            } else {
                ""
            };
            Ok(HostObject::new()
                .field("ok", false)
                .field("message", format!("Connection failed: {failure}{remedy}"))
                .field("state", inbox_state_value(&guard, tin)?)
                .into())
        }
    }
}

fn test_inbox_connection_run(
    tin: &str,
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    generation: Option<u64>,
) -> HostResult {
    let profile = {
        let guard = lock_db(db)?;
        let mut profile = load_inbox_profile(&guard, tin)?;
        // A credential written before random verification ids existed gets one before its first
        // verification; otherwise success could never be tied to the tuple that was probed.
        if profile.email_auth_method == EmailAuthMethod::AppPassword
            && profile.imap_app_password_credential_key().is_none()
        {
            let before = profile.imap_app_password_credential_id.clone();
            profile.ensure_imap_app_password_credential_key();
            if profile.imap_app_password_credential_id != before
                && profile.imap_app_password_credential_id.is_some()
            {
                guard
                    .save_profile(profile.clone())
                    .map_err(|error| HostError::new(error.to_string()))?;
            }
        }
        profile
    };
    // Verify binds its result to the exact mailbox/host/port/password it is about to test.
    // A Save that changes any of them while the probe runs cannot inherit the verdict.
    let tested_key = profile.imap_app_password_credential_key();
    // The IMAP probe runs with the lock released — it can take many seconds.
    let result = run_connection_test(&profile)?;
    apply_connection_result(db, tin, result, generation, tested_key)
}

/// The IMAP login probe leg: bir-core's `test_connection`. Tests run only a
/// fake installed on this thread through [`TEST_INBOX_CONNECTION`]; without
/// one the leg refuses, so no test reaches a mail server.
fn run_connection_test(
    profile: &TaxpayerProfile,
) -> Result<Result<Option<String>, anyhow::Error>, HostError> {
    #[cfg(test)]
    {
        TEST_INBOX_CONNECTION
            .with(|slot| slot.borrow_mut().take())
            .map(|fake| fake(profile))
            .ok_or_else(|| HostError::new("The inbox connection test is not available in tests."))
    }
    #[cfg(not(test))]
    {
        Ok(bir_core::email::test_connection(profile))
    }
}

/// The poll leg: bir-core's fetch→confirm path. Tests run only a fake
/// transport installed on this thread through [`TEST_INBOX_POLL`]; without
/// one the leg refuses, so no test fetches mail.
fn run_inbox_poll(
    email: &str,
    db: std::sync::Arc<std::sync::Mutex<Database>>,
) -> Result<(bool, bool, Option<String>), HostError> {
    #[cfg(test)]
    {
        TEST_INBOX_POLL
            .with(|slot| slot.borrow_mut().take())
            .map(|fake| fake(email, db))
            .ok_or_else(|| HostError::new("The inbox poll is not available in tests."))
    }
    #[cfg(not(test))]
    {
        Ok(bir_core::email::fetch_and_process_emails_for_address(
            email, db,
        ))
    }
}

fn feed_check_value(
    outcome: &bir_core::confirmation_sync::AccountConfirmationSyncOutcome,
) -> HostValue {
    use bir_core::confirmation_sync::AccountConfirmationSyncOutcome as Outcome;
    let object = HostObject::new().field(
        "state",
        match outcome {
            Outcome::SignedOut => "signed_out",
            Outcome::NoWaitingReturn => "no_waiting_return",
            Outcome::NoConfirmationAddress => "no_confirmation_address",
            Outcome::RateLimited { .. } => "rate_limited",
            Outcome::Failed(_) => "failed",
            Outcome::Partial { .. } => "partial",
            Outcome::Synced { .. } => "synced",
        },
    );
    match outcome {
        Outcome::Synced {
            pages,
            items,
            skipped,
            matches,
        }
        | Outcome::Partial {
            pages,
            items,
            skipped,
            matches,
        } => object
            .field("pages", HostValue::Number(*pages as f64))
            .field("items", HostValue::Number(*items as f64))
            .field("skipped", HostValue::Number(*skipped as f64))
            .field("confirmed", HostValue::Number(matches.confirmed as f64))
            .field(
                "missing_time",
                HostValue::Number(matches.missing_time as f64),
            )
            .field("unmatched", HostValue::Number(matches.unmatched as f64))
            .into(),
        Outcome::RateLimited { retry_after_unix } => object
            .field(
                "retry_after_unix",
                retry_after_unix
                    .map(|time| HostValue::Number(time as f64))
                    .unwrap_or(HostValue::Null),
            )
            .into(),
        Outcome::Failed(error) => object.field("error", error.clone()).into(),
        _ => object.into(),
    }
}

fn feed_check_success(
    outcome: &bir_core::confirmation_sync::AccountConfirmationSyncOutcome,
) -> bool {
    use bir_core::confirmation_sync::AccountConfirmationSyncOutcome as Outcome;
    matches!(
        outcome,
        Outcome::Synced { .. } | Outcome::NoWaitingReturn | Outcome::NoConfirmationAddress
    )
}

fn feed_check_problem(
    outcome: &bir_core::confirmation_sync::AccountConfirmationSyncOutcome,
) -> Option<String> {
    use bir_core::confirmation_sync::AccountConfirmationSyncOutcome as Outcome;
    match outcome {
        Outcome::Partial { .. } => {
            Some("The account confirmation feed check is incomplete; it will continue.".into())
        }
        Outcome::RateLimited { .. } => {
            Some("The account confirmation feed is rate-limited; it will retry.".into())
        }
        _ => None,
    }
}

fn run_feed_check_now(
    db: std::sync::Arc<std::sync::Mutex<Database>>,
) -> Result<bir_core::confirmation_sync::AccountConfirmationSyncOutcome, HostError> {
    #[cfg(test)]
    if let Some(fake) = TEST_FEED_CHECK.with(|slot| slot.borrow_mut().take()) {
        return Ok(fake());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(
        runtime.block_on(bir_core::confirmation_sync::sync_account_confirmations(
            db,
            bir_core::confirmation_sync::AccountConfirmationSyncCause::Manual,
        )),
    )
}

/// One user-triggered "check now" — the same inline run the legacy Cron Tasks
/// "Run now" performs, including stamping the job row with the outcome.
fn check_inbox_now_run(tin: &str, db: &std::sync::Arc<std::sync::Mutex<Database>>) -> HostResult {
    let (email, feed_waiting_before, client_root) = {
        let guard = lock_db(db)?;
        let email = load_inbox_profile(&guard, tin)?.inbox_email().to_string();
        let feed_waiting = guard
            .returns_awaiting_account_confirmation(chrono::Utc::now())
            .map(|rows| !rows.is_empty())
            .unwrap_or(false);
        let client_root = crate::client_session::client_scope(&guard)?;
        (email, feed_waiting, client_root)
    };
    let client_session = client_root.is_some();

    // The account feed is account-wide and exact-ticket based. It runs first:
    // a confirmation it stores can take a return out of the mailbox plan below.
    let feed_outcome = run_feed_check_now(db.clone())?;
    let feed_relevant = feed_waiting_before
        || !matches!(
            feed_outcome,
            bir_core::confirmation_sync::AccountConfirmationSyncOutcome::SignedOut
                | bir_core::confirmation_sync::AccountConfirmationSyncOutcome::NoConfirmationAddress
        );
    let feed_ok = feed_check_success(&feed_outcome)
        && (!feed_waiting_before
            || !matches!(
                feed_outcome,
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::NoConfirmationAddress
            ));

    if email.trim().is_empty() && !feed_relevant {
        return Err(HostError::new(
            "No inbox email is set on this profile. Save App Password credentials or connect Google first.",
        ));
    }

    let mut poll_success = true;
    let mut email_still_pending = false;
    let mut err_msg = None;
    let mut looked = false;
    if !email.trim().is_empty() {
        // Whether the check will really search the inbox: an explicit check does whenever an email-path return is
        // unconfirmed, waiting within the window or past it.
        looked = {
            let guard = lock_db(db)?;
            let plan = bir_core::email::plan_email_poll_for_address_scoped(
                &guard,
                &email,
                chrono::Utc::now(),
                client_root.as_deref(),
            );
            plan.still_pending || plan.past_window
        };
        let email_poll = run_inbox_poll(&email, db.clone())?;
        poll_success = email_poll.0;
        email_still_pending = email_poll.1;
        err_msg = email_poll.2;
    }

    let (feed_waiting_after, feed_work_remaining_after, email_still_pending_visible) = {
        let guard = lock_db(db)?;
        let waiting = guard
            .returns_awaiting_account_confirmation(chrono::Utc::now())
            .map(|rows| !rows.is_empty())
            .unwrap_or(false);
        let walking = guard
            .account_confirmation_walk_in_progress()
            .unwrap_or(false);
        let visible_pending = if client_session && !email.trim().is_empty() {
            bir_core::email::plan_email_poll_for_address_scoped(
                &guard,
                &email,
                chrono::Utc::now(),
                client_root.as_deref(),
            )
            .still_pending
        } else {
            email_still_pending
        };
        (waiting, waiting || walking, visible_pending)
    };

    let guard = lock_db(db)?;
    if feed_work_remaining_after {
        bir_core::background_cron::schedule_account_confirmation_poll(&guard);
    }
    let now = chrono::Utc::now().to_rfc3339();
    if !email.trim().is_empty() {
        let command = format!("bir_poll_email {email}");
        for mut job in guard.list_jobs().unwrap_or_default() {
            if job.command.as_deref() != Some(command.as_str())
                || matches!(job.status.as_str(), "Archived" | "Done")
            {
                continue;
            }
            job.last_run_at = Some(now.clone());
            if poll_success {
                job.output_log = Some("Email polling completed successfully.".to_string());
                job.retries = 0;
                if !email_still_pending {
                    job.status = "Archived".to_string();
                }
            } else {
                job.output_log = Some(
                    err_msg
                        .clone()
                        .unwrap_or_else(|| "Email polling failed (unknown).".to_string()),
                );
                job.retries += 1;
                job.status = if email_still_pending {
                    "Queued"
                } else {
                    "Archived"
                }
                .to_string();
            }
            let _ = guard.save_job(job);
        }
    }

    for mut job in guard.list_jobs().unwrap_or_default() {
        if job.command.as_deref()
            != Some(bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
            || matches!(job.status.as_str(), "Archived" | "Done")
        {
            continue;
        }
        if !feed_relevant {
            if !feed_work_remaining_after {
                job.status = "Archived".to_string();
                let _ = guard.save_job(job);
            }
            continue;
        }
        job.last_run_at = Some(now.clone());
        if feed_ok {
            job.output_log = Some("Account confirmation feed check completed.".to_string());
            job.retries = 0;
            if !feed_work_remaining_after {
                job.status = "Archived".to_string();
            }
        } else {
            job.output_log = Some(
                feed_check_problem(&feed_outcome)
                    .unwrap_or_else(|| "Account confirmation feed check failed.".to_string()),
            );
            job.retries += 1;
            job.status = if feed_work_remaining_after {
                "Queued"
            } else {
                "Archived"
            }
            .to_string();
        }
        let _ = guard.save_job(job);
    }

    let client_feed_problem = client_session && feed_relevant && !feed_ok;
    let feed_error = if client_feed_problem {
        Some("Could not check now; try again later.".to_string())
    } else if client_session {
        None
    } else {
        match &feed_outcome {
            bir_core::confirmation_sync::AccountConfirmationSyncOutcome::Failed(error) => {
                Some(error.clone())
            }
            _ => feed_check_problem(&feed_outcome),
        }
    };
    let feed_counts = !client_session && feed_relevant && !feed_ok;
    let ok = poll_success && !feed_counts && !client_feed_problem;
    let error = err_msg.or(if feed_counts || client_feed_problem {
        feed_error
    } else {
        None
    });
    let still_pending = email_still_pending_visible || (!client_session && feed_waiting_after);
    let result = HostObject::new()
        .field("ok", ok)
        .field("still_pending", still_pending)
        .field("looked", looked)
        .field("error", error.map_or(HostValue::Null, HostValue::Str));
    let result = if client_session {
        result
    } else {
        result.field("feed", feed_check_value(&feed_outcome))
    };
    Ok(result
        .field("state", inbox_state_value(&guard, tin)?)
        .into())
}

/// Fake poll transport installed by tests — returns the same
/// `(poll_success, still_pending, error)` triple as the real fetch.
#[cfg(test)]
type TestInboxPoll = Box<
    dyn FnOnce(&str, std::sync::Arc<std::sync::Mutex<Database>>) -> (bool, bool, Option<String>),
>;

/// Fake feed outcome installed by tests. The walk's database state is what
/// decides whether work remains; this fake exercises the outcome a capped
/// check reports.
#[cfg(test)]
type TestFeedCheck =
    Box<dyn FnOnce() -> bir_core::confirmation_sync::AccountConfirmationSyncOutcome>;

/// Fake IMAP login probe installed by tests — answers like `test_connection`.
#[cfg(test)]
type TestInboxConnection =
    Box<dyn FnOnce(&TaxpayerProfile) -> Result<Option<String>, anyhow::Error>>;

/// Fake browser sign-in installed by tests — answers like `start_oauth_flow`.
#[cfg(test)]
type TestInboxOAuth = Box<dyn FnOnce() -> Result<(String, String, String), anyhow::Error>>;

#[cfg(test)]
thread_local! {
    static TEST_INBOX_POLL: std::cell::RefCell<Option<TestInboxPoll>> =
        const { std::cell::RefCell::new(None) };
    static TEST_FEED_CHECK: std::cell::RefCell<Option<TestFeedCheck>> =
        const { std::cell::RefCell::new(None) };
    static TEST_INBOX_CONNECTION: std::cell::RefCell<Option<TestInboxConnection>> =
        const { std::cell::RefCell::new(None) };
    static TEST_INBOX_OAUTH: std::cell::RefCell<Option<TestInboxOAuth>> =
        const { std::cell::RefCell::new(None) };
}

// ---------- the account's TINs (Track D) ----------

/// The client the account's TINs are read and added through: the relay's,
/// one per process ([`bir_core::relay::submitter`]); in tests, one a test
/// installed on its thread ([`TEST_ACCOUNT_SUBMITTER`]), else none, so no
/// test reaches a server it did not start.
fn account_submitter() -> Result<std::sync::Arc<Submitter>, HostError> {
    #[cfg(test)]
    {
        TEST_ACCOUNT_SUBMITTER
            .with(|slot| slot.borrow().clone())
            .ok_or_else(|| HostError::new("The Buwiz account is not available in tests."))
    }
    #[cfg(not(test))]
    {
        bir_core::relay::account_submitter().map_err(|error| HostError::new(error.to_string()))
    }
}

#[cfg(test)]
thread_local! {
    static TEST_ACCOUNT_SUBMITTER: std::cell::RefCell<Option<std::sync::Arc<Submitter>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
static AFTER_ACCOUNT_WORK: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<u64, Box<dyn FnOnce() + Send>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

// Fixed-token account tests have no real sign-in; the process-wide session machine belongs to
// other tests running beside them. Real AccountTokens wiring tests leave this unset.
#[cfg(test)]
thread_local! {
    static IGNORE_SESSION_EPOCH_FOR_FIXED_TOKEN_TEST: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    static ROOM_SNAPSHOT_TEST_HOOK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
static BEFORE_SYNC_WRITE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<u64, Box<dyn FnOnce() + Send>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// The account verb's one session snapshot and the room that snapshot opened. A test's
/// thread-local ephemeral slot wins; otherwise this reads the snapshot's own Arc, never a room
/// re-opened after the snapshot.
fn account_room_snapshot() -> Result<
    (
        crate::session::Snap,
        std::sync::Arc<std::sync::Mutex<Database>>,
    ),
    HostError,
> {
    crate::account_gate::ensure_unlocked()?;
    let snap = crate::session::snapshot();
    #[cfg(test)]
    {
        // A test's thread-local ephemeral database wins over the process-wide session room. The
        // session machine is shared global test state; without this priority a parallel session
        // test can make a profile verb read that room instead of this test's own database.
        if let Some(handle) = crate::bir_module::thread_database_slot_for_tests() {
            return Ok((snap, handle));
        }
    }
    #[cfg(test)]
    ROOM_SNAPSHOT_TEST_HOOK.with(|slot| {
        slot.borrow_mut().take().map(|hook| hook());
    });
    crate::bir_module::open_database_slot_for(&snap).map(|handle| (snap, handle))
}

fn ignore_session_epoch_for_fixed_token_test() -> bool {
    #[cfg(test)]
    {
        IGNORE_SESSION_EPOCH_FOR_FIXED_TOKEN_TEST.with(|flag| flag.get())
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Run the client's `work` on a thread and a runtime of its own, as the
/// account verbs do, and answer it to the page. `snap` is the verb start's one snapshot: its
/// owner and epoch scope the real AccountTokens, and an answer landing after a session change is
/// refused rather than applied.
fn on_account_thread<T: Send + 'static>(
    name: &str,
    snap: crate::session::Snap,
    work: impl std::future::Future<Output = T> + Send + 'static,
    answer: impl FnOnce(T) -> HostResult + Send + 'static,
) -> Result<std::pin::Pin<Box<dyn std::future::Future<Output = HostResult> + Send>>, HostError> {
    let epoch = snap.epoch;
    let ignore_session_epoch = ignore_session_epoch_for_fixed_token_test();
    let context = snap.owner.map(|owner| {
        bir_core::account_session::SendContext::new(
            bir_core::account_session::OwnerKey {
                origin: owner.origin,
                user_id: owner.user_id,
            },
            epoch,
        )
    });
    crate::cloud_account::spawn_account(name, move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| HostError::new(error.to_string()))?;
        let outcome = if let Some(context) = context {
            runtime.block_on(bir_core::account_session::SEND_CONTEXT.scope(context, work))
        } else {
            runtime.block_on(work)
        };
        #[cfg(test)]
        AFTER_ACCOUNT_WORK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&epoch)
            .map(|hook| hook());
        let session_changed = !ignore_session_epoch && crate::session::snapshot().epoch != epoch;
        if session_changed {
            return Err(HostError::new("The signed-in account changed; try again."));
        }
        answer(outcome)
    })
}

/// Every branch of every tax profile on this device: `(tin_root, branch_code)`.
fn local_branches(db: &Database) -> Result<Vec<(String, String)>, HostError> {
    Ok(db
        .list_taxpayers()
        .map_err(host_error)?
        .into_iter()
        .flat_map(|taxpayer| taxpayer.branches)
        .map(|branch| (branch.tin_root, branch.branch_code))
        .collect())
}

fn tin_state(next: Next) -> &'static str {
    match next {
        Next::Send => "activated",
        Next::Wait => "pending",
        Next::Fix => "fix",
    }
}

const ASK_AGAIN_SECONDS: i64 = 7 * 86_400;
const HELD_SHARE_MESSAGE: &str =
    "Sending for this TIN is not available right now. Try again later.";

fn access_request_state_name(state: &AccessRequestState) -> String {
    match state {
        AccessRequestState::Open => "open".into(),
        AccessRequestState::Declined => "declined".into(),
        AccessRequestState::View => "view".into(),
        AccessRequestState::File => "file".into(),
        AccessRequestState::Expired => "expired".into(),
        AccessRequestState::Other(state) => state.clone(),
    }
}

fn share_role_name(role: &ShareRole) -> String {
    match role {
        ShareRole::View => "view".into(),
        ShareRole::File => "file".into(),
        ShareRole::Other(role) => role.clone(),
    }
}

/// The derived sharing state. A live share decides first: `file` is `full`
/// exactly when the row itself says it can send, and `held` otherwise; an
/// unknown future role is treated as the least share, view. Without a share,
/// the latest request words the state; `taken_back` and unknown request
/// states read as no open ask.
fn tin_share_state(row: &AccountTin, now: i64) -> &'static str {
    if let Some(shared) = &row.shared {
        return match shared.role {
            ShareRole::File => {
                if row.can_send {
                    "full"
                } else {
                    "held"
                }
            }
            ShareRole::View | ShareRole::Other(_) => "view",
        };
    }
    if let Some(request) = &row.access_request {
        match request.state {
            AccessRequestState::Open => return "asked",
            AccessRequestState::Declined => {
                if request
                    .answered_at
                    .is_some_and(|answered| answered + ASK_AGAIN_SECONDS > now)
                {
                    return "declined";
                }
            }
            AccessRequestState::View | AccessRequestState::File => return "ended",
            AccessRequestState::Expired | AccessRequestState::Other(_) => {}
        }
    }
    if row.owned_elsewhere {
        "can_ask"
    } else {
        "none"
    }
}

fn tin_ask_again_at(row: &AccountTin) -> Option<i64> {
    row.access_request
        .as_ref()
        .filter(|request| matches!(request.state, AccessRequestState::Declined))
        .and_then(|request| request.answered_at)
        .map(|answered| answered + ASK_AGAIN_SECONDS)
}

fn tin_share_note(share: &str) -> Option<&'static str> {
    match share {
        "view" => Some(bir_core::bir_submit::wire::VIEW_ONLY_MESSAGE),
        "held" => Some(HELD_SHARE_MESSAGE),
        "ended" => Some(bir_core::bir_submit::wire::SHARE_ENDED_MESSAGE),
        _ => None,
    }
}

/// A row reduced to what the screens show. `action_url` is the row's, which
/// the client kept only when it is a page of the account site
/// (`pinned_account_url`), and only for a row to fix.
fn tin_status_row(row: &AccountTin, stale: bool, fetched_at: i64) -> Value {
    let share = tin_share_state(row, chrono::Utc::now().timestamp());
    let shared = row.shared.as_ref().map(|shared| {
        serde_json::json!({
            "role": share_role_name(&shared.role),
            "since": shared.since,
        })
    });
    let access_request = row.access_request.as_ref().map(|request| {
        serde_json::json!({
            "state": access_request_state_name(&request.state),
            "asked_at": request.asked_at,
            "answered_at": request.answered_at,
        })
    });
    serde_json::json!({
        "profile_id": (!row.id.is_empty()).then(|| row.id.clone()),
        "tin_root": row.key.root(),
        "branch": row.key.branch(),
        "state": tin_state(row.next),
        "server_status": tin_status_name(&row.status),
        "message": row.message,
        "action_url": row.action_url.as_deref().filter(|_| row.next == Next::Fix),
        "test_only": row.test_only,
        "can_send": row.can_send,
        "owned_elsewhere": row.owned_elsewhere,
        "shared": shared,
        "access_request": access_request,
        "share": share,
        "ask_again_at": tin_ask_again_at(row),
        "share_note": tin_share_note(share),
        "stale": stale,
        "fetched_at": fetched_at,
    })
}

/// The account's rows, one per TIN and branch, then, when the list is
/// complete, a `not_activated` row for each of `local` the list lacks (a
/// TIN missing from an incomplete list may be on the account).
fn tin_status_list(
    list: &AccountTins,
    local: &[(String, String)],
    sync_changed: bool,
    sync_error: Option<&str>,
) -> Value {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for row in &list.rows {
        if seen.insert(row.key.clone())
            && let Some(row) = list.find(&row.key)
        {
            rows.push(tin_status_row(row, list.stale, list.fetched_at));
        }
    }
    if list.complete {
        for (root, branch) in local {
            let Some(key) = TinKey::parse(&format!("{root}{branch}")) else {
                continue;
            };
            if seen.insert(key.clone()) {
                rows.push(serde_json::json!({
                    "profile_id": null,
                    "tin_root": key.root(),
                    "branch": key.branch(),
                    "state": "not_activated",
                    "server_status": null,
                    "message": null,
                    "action_url": null,
                    "test_only": false,
                    "can_send": false,
                    "owned_elsewhere": false,
                    "shared": null,
                    "access_request": null,
                    "share": "none",
                    "ask_again_at": null,
                    "share_note": null,
                    "stale": list.stale,
                    "fetched_at": list.fetched_at,
                }));
            }
        }
    }
    serde_json::json!({
        "rows": rows,
        "complete": list.complete,
        "stale": list.stale,
        "fetched_at": list.fetched_at,
        "sync_changed": sync_changed,
        "sync_error": sync_error,
    })
}

const ACCOUNT_PROFILE_SYNC_ERROR: &str = "Your Buwiz profiles could not be saved on this device.";
/// The room's memory of a sync answer that ended in [`ACCOUNT_PROFILE_SYNC_ERROR`]. A cached
/// account read retries while this is set; an answer without it never calls a failed pull successful.
const ACCOUNT_PROFILE_SYNC_FAILED_SETTING: &str = "account_profile_sync_failed";

/// `account_tins(max_age)`. Needs the filing data open, as every verb that
/// reads tax profiles does ([`with_reader`]: signed in to Buwiz); the room
/// lock adds its owner check here.
fn account_tins(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let max_age = arguments.integer(0)?;
    let (snap, room) = account_room_snapshot()?;
    let local = {
        let room = bir_core::lock_timing::lock(&room)
            .map_err(|_| HostError::new("database lock poisoned"))?;
        local_branches(&room)?
    };
    let submitter = account_submitter()?;
    let sync_room = room.clone();
    let epoch = snap.epoch;
    let ignore_session_epoch = ignore_session_epoch_for_fixed_token_test();
    on_account_thread(
        "buwiz-account-tins",
        snap,
        async move { submitter.account_tins(max_age).await },
        move |read| {
            let list = read.map_err(|error| HostError::new(error.to_string()))?;
            let mut sync_changed = false;
            let mut sync_error: Option<String> = None;
            let mut drain_due = false;
            if !list.stale {
                match bir_core::lock_timing::lock(&sync_room) {
                    Ok(room) => {
                        let mut last_sync_failed = match room
                            .get_setting(ACCOUNT_PROFILE_SYNC_FAILED_SETTING)
                        {
                            Ok(value) => value.is_some(),
                            Err(error) => {
                                tracing::warn!(error = %error, "Account tax-profile sync state could not be read; retrying the sync");
                                true
                            }
                        };
                        if !list.from_cache || last_sync_failed {
                            #[cfg(test)]
                            let before_sync_write = BEFORE_SYNC_WRITE
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .remove(&epoch);
                            #[cfg(test)]
                            if let Some(hook) = before_sync_write {
                                hook();
                            }
                            // The outer answer guard is before the room lock; the epoch must be
                            // read again now that the lock is held, immediately before any write.
                            if !ignore_session_epoch && crate::session::snapshot().epoch != epoch {
                                return Err(HostError::new(
                                    "The signed-in account changed; try again.",
                                ));
                            }
                            match bir_core::account_profile_sync::sync_account_profiles(
                                &room, &list.rows,
                            ) {
                                Ok(report) => {
                                    sync_changed = report.branches_created
                                        + report.branches_renamed
                                        + report.branches_type_confirmed
                                        + report.branches_server_facts_changed
                                        + report.details_changed
                                        > 0;
                                    if last_sync_failed {
                                        match room
                                            .delete_setting(ACCOUNT_PROFILE_SYNC_FAILED_SETTING)
                                        {
                                            Ok(()) => last_sync_failed = false,
                                            Err(error) => {
                                                tracing::warn!(error = %error, "Account tax-profile sync state could not be cleared");
                                            }
                                        }
                                    }
                                }
                                Err(error) => {
                                    tracing::warn!(error = %error, "Account tax-profile sync failed; the local room stays usable");
                                    if let Err(error) =
                                        room.set_setting(ACCOUNT_PROFILE_SYNC_FAILED_SETTING, "1")
                                    {
                                        tracing::warn!(error = %error, "Account tax-profile sync state could not be written");
                                    }
                                    last_sync_failed = true;
                                }
                            }
                        }
                        if last_sync_failed {
                            sync_error = Some(ACCOUNT_PROFILE_SYNC_ERROR.to_owned());
                        }
                        if sync_error.is_none() {
                            drain_due = true;
                        }
                    }
                    Err(_) => {
                        tracing::warn!("Account tax-profile sync skipped: database lock poisoned");
                        sync_error = Some(ACCOUNT_PROFILE_SYNC_ERROR.to_owned());
                    }
                }
            }
            // The drain is kicked with the room lock released: the drain's own
            // first step takes that lock, and a kick inside the scope would
            // start the thread against a lock the caller still holds.
            if drain_due {
                kick_details_drain();
            }
            Ok(crate::bir_module::json(tin_status_list(
                &list,
                &local,
                sync_changed,
                sync_error.as_deref(),
            )))
        },
    )
}

/// `activate_tin(tin_full)`: the explicit "Activate this TIN to send". The
/// kind is the tax profile's type (an individual is personal, any other
/// type a business) and the registered name its name; the room keeps no
/// trade name, so none is sent. Needs the filing data open as
/// [`account_tins`] does; the room lock adds its owner check here.
fn activate_tin(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let tin = arguments.string(0)?.to_owned();
    let key = TinKey::parse(&tin)
        .filter(|_| tin.chars().filter(char::is_ascii_digit).count() == 14)
        .ok_or_else(|| HostError::new("Give the tax profile's TIN with its branch: 14 digits."))?;
    let (snap, room) = account_room_snapshot()?;
    let (kind, registered_name) = {
        let db = bir_core::lock_timing::lock(&room)
            .map_err(|_| HostError::new("database lock poisoned"))?;
        let taxpayer = db
            .get_taxpayer(key.root())
            .map_err(host_error)?
            .filter(|taxpayer| {
                taxpayer
                    .branches
                    .iter()
                    .any(|branch| branch.branch_code == key.branch())
            })
            .ok_or_else(|| HostError::new("This tax profile is not on this device."))?
            .taxpayer;
        if !taxpayer.taxpayer_type_confirmed {
            return Err(HostError::new(
                "Choose this profile's taxpayer type before activating the TIN.",
            ));
        }
        let kind = if taxpayer.taxpayer_type == TaxpayerType::Individual {
            TinKind::Individual
        } else {
            TinKind::NonIndividual
        };
        (kind, taxpayer.name)
    };
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-activate-tin",
        snap,
        async move {
            submitter
                .add_account_tin(kind, &key, &registered_name, None)
                .await
        },
        |added| match added {
            Ok(Some(row)) => Ok(crate::bir_module::json(tin_status_row(
                &row,
                false,
                bir_core::bir_submit::device::now(),
            ))),
            Ok(None) => Ok(HostValue::Null),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

// ---------- optional verification at profile creation (A2/A3) ----------

fn tin_status_name(status: &TinStatus) -> String {
    status.as_str().to_owned()
}

fn verification_profile_json(profile: &AccountTaxProfile) -> Value {
    serde_json::json!({
        "profile_id": profile.row.id,
        "tin_root": profile.row.key.root(),
        "branch": profile.row.key.branch(),
        "state": tin_state(profile.row.next),
        "status": tin_status_name(&profile.row.status),
        "message": profile.row.message,
        "required": profile.verification.required,
        "required_if_company": profile.verification.required_if_company,
        "documents": profile.verification.documents.iter().map(|document| serde_json::json!({
            "kind": document.kind,
            "filename": document.filename,
            "content_type": document.content_type,
            "size_bytes": document.size_bytes,
            "sha256": document.sha256,
        })).collect::<Vec<_>>(),
        "fix_reasons": profile.verification.fix_reasons.iter().map(|reason| serde_json::json!({
            "code": reason.code,
            "label": reason.label,
            "message": reason.message,
        })).collect::<Vec<_>>(),
        "fix_note": profile.verification.fix_note,
    })
}

fn verification_handoff_json(handoff: &TaxProfileHandoff) -> Value {
    serde_json::json!({
        "url": handoff.url,
        "state": handoff.state,
        "expires_at": handoff.expires_at,
        "received": handoff.received,
    })
}

struct VerificationSetup {
    key: TinKey,
    registered_name: String,
    kind: TinKind,
    profile_id: Option<String>,
    papers: Vec<TaxProfilePaper>,
    kinds: Vec<String>,
}

/// Parse the verify/hand-off input and prove the tax-profile branch is in
/// this room before any account work starts. Paper bytes enter as base64
/// because the host boundary carries only plain values; they are decoded to
/// memory and never written by this layer.
fn verification_setup(
    arguments: &HostArguments,
    require_local: bool,
) -> Result<VerificationSetup, HostError> {
    let tin = arguments.string(0)?.to_owned();
    let key = TinKey::parse(&tin)
        .filter(|_| tin.chars().filter(char::is_ascii_digit).count() == 14)
        .ok_or_else(|| HostError::new("Give the tax profile's TIN with its branch: 14 digits."))?;
    let input = object_argument(arguments, 1)?;
    let (_, room) = account_room_snapshot()?;
    let taxpayer = {
        let db = bir_core::lock_timing::lock(&room)
            .map_err(|_| HostError::new("database lock poisoned"))?;
        db.get_taxpayer(key.root())
            .map_err(host_error)?
            .filter(|taxpayer| {
                taxpayer
                    .branches
                    .iter()
                    .any(|branch| branch.branch_code == key.branch())
            })
            .map(|found| found.taxpayer)
    };
    if require_local && taxpayer.is_none() {
        return Err(HostError::new("This tax profile is not on this device."));
    }
    let input_name = optional_string(&input, "registered_name")?
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let registered_name = taxpayer
        .as_ref()
        .map(|taxpayer| taxpayer.name.clone())
        .or(input_name)
        .ok_or_else(|| HostError::new("Enter the registered name first."))?;
    let input_business = input.get("business").and_then(Value::as_bool);
    let business = if taxpayer
        .as_ref()
        .is_some_and(|taxpayer| taxpayer.taxpayer_type != TaxpayerType::Individual)
    {
        true
    } else {
        input_business.unwrap_or(false)
    };
    let kind = if business {
        TinKind::NonIndividual
    } else {
        TinKind::Individual
    };
    let profile_id = optional_string(&input, "profile_id")?
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty());
    let mut papers = Vec::new();
    if let Some(items) = input.get("papers").and_then(Value::as_array) {
        for item in items {
            let kind = item
                .get("kind")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|kind| !kind.is_empty())
                .ok_or_else(|| HostError::new("Each verification paper needs a kind."))?
                .to_owned();
            if !verification_paper_kind(&kind) {
                return Err(HostError::new(
                    "This paper does not belong to TIN verification.",
                ));
            }
            let encoded = item
                .get("data_base64")
                .and_then(Value::as_str)
                .ok_or_else(|| HostError::new("Each verification paper needs its bytes."))?;
            let bytes = data_encoding::BASE64
                .decode(encoded.as_bytes())
                .map_err(|_| HostError::new("A verification paper's bytes are not readable."))?;
            let filename = item
                .get("filename")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or(&kind)
                .to_owned();
            let content_type = item
                .get("content_type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            papers.push(TaxProfilePaper {
                kind,
                filename,
                content_type,
                bytes,
            });
        }
    }
    let mut kinds = Vec::new();
    if let Some(items) = input.get("kinds").and_then(Value::as_array) {
        for item in items {
            let kind = item
                .as_str()
                .map(str::trim)
                .filter(|kind| !kind.is_empty())
                .ok_or_else(|| HostError::new("Each verification hand-off kind needs a name."))?;
            if !verification_paper_kind(kind) {
                return Err(HostError::new(
                    "This paper does not belong to TIN verification.",
                ));
            }
            kinds.push(kind.to_owned());
        }
    }
    Ok(VerificationSetup {
        key,
        registered_name,
        kind,
        profile_id,
        papers,
        kinds,
    })
}

fn verification_reread_error(error: TinsError) -> PaperError {
    match error {
        TinsError::SignedOut => PaperError::SignedOut,
        TinsError::Offline => PaperError::Offline,
        TinsError::Server { code, message } => PaperError::Other { code, message },
        TinsError::Banned => PaperError::Other {
            code: "account_banned".into(),
            message: TinsError::Banned.to_string(),
        },
        TinsError::RateLimited { until } => PaperError::Other {
            code: "rate_limited".into(),
            message: TinsError::RateLimited { until }.to_string(),
        },
    }
}

async fn find_or_create_verification_row(
    submitter: std::sync::Arc<Submitter>,
    setup: &VerificationSetup,
) -> Result<String, bir_core::bir_submit::PaperError> {
    // A retry after the first POST landed can find the row it already made;
    // creating it again would only answer tin_already_added.
    if let Ok(read) = submitter.account_tins(0).await
        && let Some(row) = read.rows.iter().find(|row| row.key == setup.key)
    {
        return Ok(row.id.clone());
    }
    let row = match submitter
        .create_account_tax_profile(setup.kind, &setup.key, &setup.registered_name, None)
        .await
    {
        Ok(row) => row,
        Err(error) if error.code() == "tin_already_added" => {
            // The first list read may have failed or raced another add. The
            // server has the row: read it again and use it instead of failing
            // a verify whose TIN is already where it needs to be.
            let read = submitter
                .account_tins(0)
                .await
                .map_err(verification_reread_error)?;
            if let Some(row) = read.rows.iter().find(|row| row.key == setup.key) {
                return Ok(row.id.clone());
            }
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    Ok(row.id)
}

async fn ensure_verification_row(
    submitter: std::sync::Arc<Submitter>,
    setup: &VerificationSetup,
) -> Result<String, bir_core::bir_submit::PaperError> {
    let mut stale_row = None;
    if let Some(profile_id) = &setup.profile_id {
        // A hand-off row belongs to the TIN it was opened for. Editing the TIN
        // afterwards must never send that row for review under the wrong TIN.
        match submitter.account_tax_profile(profile_id).await {
            Ok(row) if row.row.key == setup.key => return Ok(profile_id.clone()),
            Ok(_) => stale_row = Some(profile_id.clone()),
            Err(bir_core::bir_submit::PaperError::Server { status: 404, .. }) => {}
            Err(error) => return Err(error),
        }
    }
    // Find or make the right TIN's row first. If that fails, the old row and
    // the papers it holds stay exactly where the person left them.
    let row_id = find_or_create_verification_row(submitter.clone(), setup).await?;
    if let Some(profile_id) = stale_row {
        // The hand-off row holds the person's papers and belongs to the
        // old TIN. Never leave it on the account once the TIN changed.
        match submitter.delete_account_tax_profile(&profile_id).await {
            Ok(()) => {}
            Err(bir_core::bir_submit::PaperError::Server { status: 404, .. }) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(row_id)
}

fn practice_verification_refusal(practice: bool) -> Option<HostError> {
    practice.then(|| HostError::new("This is a practice account: Buwiz never reviews its papers."))
}

fn create_verify_tin(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if let Some(refusal) = practice_verification_refusal(bir_core::transport::practice_account()) {
        return Err(refusal);
    }
    let setup = verification_setup(arguments, true)?;
    if setup.papers.is_empty() && setup.profile_id.is_none() {
        return Err(HostError::new(
            "Add the required photos or remove them to create without verifying.",
        ));
    }
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    let registered_name = setup.registered_name.clone();
    on_account_thread(
        "buwiz-account-create-verify-tin",
        snap,
        async move {
            let profile_id = match ensure_verification_row(submitter.clone(), &setup).await {
                Ok(id) => id,
                Err(error) => return Err(error),
            };
            submitter
                .send_account_tax_profile_papers(&profile_id, &registered_name, &setup.papers)
                .await
        },
        |sent| match sent {
            Ok(profile) => Ok(crate::bir_module::json(verification_profile_json(&profile))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn my_tins_url_for(account_url: &str) -> Option<String> {
    let url = format!("{}/tins", account_url.trim_end_matches('/'));
    if cfg!(debug_assertions) {
        bir_core::bir_submit::tins::pinned_url_against_site(&url, account_url)
    } else {
        bir_core::bir_submit::tins::pinned_account_url(&url)
    }
}

fn my_tins_url() -> Option<String> {
    let server = bir_core::cloud_account::configured_account().ok()?;
    // Android development builds supply the mock origin through bir-core's
    // configuration registry, which `pinned_account_url`'s process-environment
    // override cannot see. A debug build pins to that configured origin; a
    // release build's pin stays the production account site.
    my_tins_url_for(&server.url)
}

fn paper_status(error: &bir_core::bir_submit::PaperError) -> Option<u16> {
    match error {
        bir_core::bir_submit::PaperError::Server { status, .. } => Some(*status),
        _ => None,
    }
}

fn replace_verification_profile(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let setup = verification_setup(arguments, false)?;
    let profile_id = setup
        .profile_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| HostError::new("The account profile id is missing."))?;
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-replace-verification-profile",
        snap,
        async move {
            let mut answer = serde_json::json!({
                "deleted": false,
                "profile_id": Value::Null,
                "needs_website": false,
                "my_tins_url": Value::Null,
                "error": Value::Null,
            });
            match submitter.delete_account_tax_profile(&profile_id).await {
                Ok(()) => {
                    answer["deleted"] = Value::Bool(true);
                    match submitter
                        .create_account_tax_profile(
                            setup.kind,
                            &setup.key,
                            &setup.registered_name,
                            None,
                        )
                        .await
                    {
                        Ok(row) => answer["profile_id"] = Value::from(row.id),
                        Err(error) => answer["error"] = Value::from(error.to_string()),
                    }
                }
                Err(error) => {
                    if matches!(paper_status(&error), Some(404 | 405 | 409)) {
                        answer["needs_website"] = Value::Bool(true);
                        answer["my_tins_url"] = Value::from(my_tins_url());
                    }
                    answer["error"] = Value::from(error.to_string());
                }
            }
            answer
        },
        |answer| Ok(crate::bir_module::json(answer)),
    )
}

fn invite_json(invite: &bir_core::bir_submit::AccountInvite) -> Value {
    serde_json::json!({
        "id": invite.id,
        "tin_masked": invite.tin_masked,
        "registered_name": invite.registered_name,
        "role": invite.role,
        "inviter_email": invite.inviter_email,
        "created_at": invite.created_at,
        "expires_at": invite.expires_at,
    })
}

fn account_invites(
    _arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-invites",
        snap,
        async move { submitter.account_invites().await },
        |read| match read {
            Ok(read) => Ok(crate::bir_module::json(serde_json::json!({
                "invites": read.invites.iter().map(invite_json).collect::<Vec<_>>(),
                "unreadable_count": read.unreadable_count,
                "unreadable_notice": (read.unreadable_count > 0).then_some("Some invites could not be read."),
            }))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn share_request_json(request: &bir_core::bir_submit::ShareRequest) -> Value {
    serde_json::json!({
        "id": request.id,
        "tax_profile_id": request.tax_profile_id,
        "state": request.state,
        "asked_at": request.asked_at,
        "answered_at": request.answered_at,
    })
}

fn ask_to_file(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    if profile_id.trim().is_empty() {
        return Err(HostError::new("The account profile id is missing."));
    }
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-ask-to-file",
        snap,
        async move { submitter.ask_to_file(&profile_id).await },
        |asked| match asked {
            Ok(request) => Ok(crate::bir_module::json(serde_json::json!({
                "state_changed": false,
                "request": share_request_json(&request),
            }))),
            Err(error) if error.refreshes_list() => {
                Ok(crate::bir_module::json(serde_json::json!({
                    "state_changed": true,
                    "request": null,
                })))
            }
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn masked_tin_parts(masked: &str) -> Option<(&str, &str)> {
    let parts: Vec<&str> = masked.split('-').collect();
    match parts.as_slice() {
        ["***", "***", root, branch] if root.len() == 3 && branch.len() == 5 => {
            Some((root, branch))
        }
        _ => None,
    }
}

fn matching_access_row<'a>(rows: &'a [AccountTin], masked: &str) -> Option<&'a AccountTin> {
    let (root_end, branch) = masked_tin_parts(masked)?;
    let mut matches = rows
        .iter()
        .filter(|row| row.key.root().ends_with(root_end) && row.key.branch() == branch);
    let first = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(first)
}

fn account_access_request_json(
    request: &bir_core::bir_submit::AccountAccessRequest,
    rows: Option<&[AccountTin]>,
) -> Value {
    let matched = rows.and_then(|rows| matching_access_row(rows, &request.tin_masked));
    serde_json::json!({
        "id": request.id,
        "requester_email": request.requester_email,
        "tax_profile_id": request.tax_profile_id,
        "tin_masked": request.tin_masked,
        "state": request.state,
        "asked_at": request.asked_at,
        "tin_root": matched.map(|row| row.key.root()),
        "branch": matched.map(|row| row.key.branch()),
        "registered_name": matched.map(|row| row.registered_name.clone()),
    })
}

fn account_access_requests(
    _arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-access-requests",
        snap,
        async move {
            let requests = submitter.access_requests().await?;
            let tins = submitter.account_tins(60).await.ok();
            Ok::<_, bir_core::bir_submit::ShareError>((requests, tins))
        },
        |read| match read {
            Ok((requests, tins)) => Ok(crate::bir_module::json(serde_json::json!({
                "requests": requests.iter().map(|request| {
                    account_access_request_json(
                        request,
                        tins.as_ref().map(|list| list.rows.as_slice()),
                    )
                }).collect::<Vec<_>>(),
            }))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn answer_access_request(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let id = arguments.string(0)?.to_owned();
    let answer = match arguments.string(1)? {
        "decline" => bir_core::bir_submit::ShareAnswer::Decline,
        "view" => bir_core::bir_submit::ShareAnswer::View,
        "file" => bir_core::bir_submit::ShareAnswer::File,
        _ => return Err(HostError::new("Answer must be decline, view or file.")),
    };
    if id.trim().is_empty() {
        return Err(HostError::new("The access request id is missing."));
    }
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-answer-access-request",
        snap,
        async move { submitter.answer_access_request(&id, answer).await },
        |answered| match answered {
            Ok(request) => Ok(crate::bir_module::json(share_request_json(&request))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn test_sharing(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if !bir_core::db::test_environment() {
        return Err(HostError::new(
            "test_sharing exists only in the test environment.",
        ));
    }
    let tin = arguments.string(0)?.to_owned();
    let act = arguments.string(1)?.to_owned();
    let value = arguments.string(2)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-test-sharing",
        snap,
        async move { submitter.test_sharing(&tin, &act, &value).await },
        |changed| match changed {
            Ok(()) => Ok(HostValue::Null),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn verification_profile(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    if profile_id.trim().is_empty() {
        return Err(HostError::new("The account profile id is missing."));
    }
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-verification-profile",
        snap,
        async move { submitter.account_tax_profile(&profile_id).await },
        |read| match read {
            Ok(profile) => Ok(crate::bir_module::json(verification_profile_json(&profile))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn test_set_verification_state(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if !bir_core::db::test_environment() {
        return Err(HostError::new(
            "test_set_verification_state exists only in the test environment.",
        ));
    }
    let profile_id = arguments.string(0)?.to_owned();
    let state = arguments.string(1)?.to_owned();
    let message = arguments.string(2)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-test-verification-state",
        snap,
        async move {
            submitter
                .test_set_account_tax_profile_state(
                    &profile_id,
                    &state,
                    if message.is_empty() {
                        None
                    } else {
                        Some(message.as_str())
                    },
                )
                .await
        },
        |changed| match changed {
            Ok(profile) => Ok(crate::bir_module::json(verification_profile_json(&profile))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn delete_verification_paper(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if let Some(refusal) = practice_verification_refusal(bir_core::transport::practice_account()) {
        return Err(refusal);
    }
    let profile_id = arguments.string(0)?.to_owned();
    let kind = arguments.string(1)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-delete-verification-paper",
        snap,
        async move {
            submitter
                .delete_account_tax_profile_document(&profile_id, &kind)
                .await
        },
        |removed| match removed {
            Ok(()) => Ok(HostValue::Null),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn create_verification_handoff(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if let Some(refusal) = practice_verification_refusal(bir_core::transport::practice_account()) {
        return Err(refusal);
    }
    let setup = verification_setup(arguments, false)?;
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-verification-handoff",
        snap,
        async move {
            let profile_id = ensure_verification_row(submitter.clone(), &setup).await?;
            let handoff = submitter
                .create_account_tax_profile_handoff(&profile_id, &setup.kinds)
                .await?;
            Ok((profile_id, handoff))
        },
        |made: Result<(String, TaxProfileHandoff), bir_core::bir_submit::PaperError>| match made {
            Ok((profile_id, handoff)) => Ok(crate::bir_module::json(serde_json::json!({
                "profile_id": profile_id,
                "handoff": verification_handoff_json(&handoff),
            }))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn poll_verification_handoff(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "buwiz-account-poll-verification-handoff",
        snap,
        async move { submitter.account_tax_profile_handoff(&profile_id).await },
        |read| match read {
            Ok(handoff) => Ok(crate::bir_module::json(verification_handoff_json(&handoff))),
            Err(error) => Err(HostError::new(error.to_string())),
        },
    )
}

fn loopback_handoff_parts(url: &str) -> Result<(String, String), HostError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        HostError::new("The test phone upload only takes a loopback http hand-off link.")
    })?;
    let (authority, path) = rest
        .split_once('/')
        .ok_or_else(|| HostError::new("The hand-off link has no path."))?;
    let host = authority.split(':').next().unwrap_or_default();
    if !matches!(host, "127.0.0.1" | "localhost") {
        return Err(HostError::new(
            "The test phone upload only takes a loopback hand-off link.",
        ));
    }
    Ok((authority.to_owned(), format!("/{path}")))
}

fn test_handoff_upload(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    if !bir_core::db::test_environment() {
        return Err(HostError::new(
            "test_handoff_upload exists only in the test environment.",
        ));
    }
    let url = arguments.string(0)?.to_owned();
    let kind = arguments.string(1)?.to_owned();
    let content_type = arguments.string(2)?.to_owned();
    let data_base64 = arguments.string(3)?.to_owned();
    if data_base64.len() > 14 * 1024 * 1024 {
        return Err(HostError::new("Each photo or PDF can be 10 MB at most."));
    }
    let bytes = data_encoding::BASE64
        .decode(data_base64.as_bytes())
        .map_err(|_| HostError::new("The test phone paper is not base64."))?;
    if bytes.len() > bir_core::bir_submit::verification::MAX_PAPER_BYTES {
        return Err(HostError::new("Each photo or PDF can be 10 MB at most."));
    }
    if kind
        .bytes()
        .any(|byte| !byte.is_ascii_alphanumeric() && byte != b'_')
        || content_type
            .bytes()
            .any(|byte| matches!(byte, b'\r' | b'\n'))
    {
        return Err(HostError::new(
            "The test phone paper's kind or content type is not readable.",
        ));
    }
    let (authority, path) = loopback_handoff_parts(&url)?;
    Ok(async move {
        use std::io::{Read, Write};
        fn exchange(authority: &str, request: &[u8], bytes: &[u8]) -> Result<Vec<u8>, HostError> {
            let mut stream = std::net::TcpStream::connect(authority)
                .map_err(|_| HostError::new("The local hand-off server cannot be reached."))?;
            if stream.write_all(request).is_err() || stream.write_all(bytes).is_err() {
                return Err(HostError::new("The test phone paper could not be written."));
            }
            let mut answer = Vec::new();
            if stream.read_to_end(&mut answer).is_err() {
                return Err(HostError::new("The local hand-off server did not answer."));
            }
            Ok(answer)
        }
        fn status(answer: &[u8]) -> u16 {
            String::from_utf8_lossy(answer)
                .split_whitespace()
                .nth(1)
                .and_then(|code| code.parse::<u16>().ok())
                .unwrap_or(0)
        }
        // Open the one-time link exactly as the phone browser does before its upload.
        let open = format!("GET {path} HTTP/1.1\r\nhost: {authority}\r\nconnection: close\r\n\r\n");
        let opened = exchange(&authority, open.as_bytes(), &[])?;
        if status(&opened) != 200 {
            return Err(HostError::new("The test phone link did not open."));
        }
        let upload_path = format!("{path}/{kind}");
        let request = format!(
            "PUT {upload_path} HTTP/1.1\r\nhost: {authority}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            bytes.len()
        );
        let answer = exchange(&authority, request.as_bytes(), &bytes)?;
        let status = status(&answer);
        if status == 200 {
            Ok(HostValue::Null)
        } else {
            Err(HostError::new(format!(
                "The test phone paper was refused ({status})."
            )))
        }
    })
}

fn verification_qr_svg(arguments: &HostArguments) -> HostResult {
    let text = arguments.string(0)?;
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| HostError::new("The phone link is too long for a QR code."))?;
    let size = qr.size();
    let border = 4;
    let view = size + border * 2;
    let mut path = String::new();
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                use std::fmt::Write as _;
                write!(path, "M{},{}h1v1h-1z", x + border, y + border)
                    .map_err(|error| HostError::new(error.to_string()))?;
            }
        }
    }
    Ok(HostValue::Str(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {view} {view}\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path fill=\"#000\" d=\"{path}\"/></svg>"
    )))
}

/// §A.4: a thread started for a room — the inbox OAuth, verify and check threads — returns its result
/// only while the open room's generation is still the one it captured at spawn; after the room changed
/// the result is dropped and logged, never written into the new room. `None` at spawn is single-room
/// mode (no generations), and the guard does not apply. The account and email threads (`spawn_account`)
/// carry no room.
async fn finish_room_thread(
    generation: Option<u64>,
    receiver: futures::channel::oneshot::Receiver<HostResult>,
    failed: &'static str,
) -> HostResult {
    let result = receiver
        .await
        .unwrap_or_else(|_| Err(HostError::new(failed)));
    if let Some(captured) = generation
        && crate::session::snapshot()
            .room
            .map(|(_, generation, _, _)| generation)
            != Some(captured)
    {
        tracing::warn!(
            captured,
            current = ?crate::session::snapshot()
                .room
                .map(|(_, generation, _, _)| generation),
            "room thread result dropped: the room changed while it ran"
        );
        return Err(HostError::new(
            "the room changed while this ran; its result was dropped",
        ));
    }
    result
}

fn connect_inbox_oauth(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let tin = arguments.string(0)?.to_owned();
    // X4/F4: the handle and the generation are one read of the slot; a switch between two reads
    // would write this thread's result into the wrong room as "not stale".
    let snap = crate::session::snapshot();
    let slot_generation = snap.room.as_ref().map(|(_, generation, _, _)| *generation);
    let (db, generation) = match crate::bir_module::thread_slot_handle()? {
        Some(handle) => (handle, None),
        None => match snap.room {
            Some((handle, generation, _, _)) => (handle, Some(generation)),
            None => (database_handle()?, slot_generation),
        },
    };
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    std::thread::Builder::new()
        .name("inbox-oauth".into())
        .spawn(move || {
            let _ = sender.send(connect_inbox_oauth_run(&tin, &db, generation));
        })
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(async move { finish_room_thread(generation, receiver, "OAuth thread failed").await })
}

fn test_inbox_connection(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let tin = arguments.string(0)?.to_owned();
    // X4/F4: the handle and the generation are one read of the slot; a switch between two reads
    // would write this thread's result into the wrong room as "not stale".
    let snap = crate::session::snapshot();
    let slot_generation = snap.room.as_ref().map(|(_, generation, _, _)| *generation);
    let (db, generation) = match crate::bir_module::thread_slot_handle()? {
        Some(handle) => (handle, None),
        None => match snap.room {
            Some((handle, generation, _, _)) => (handle, Some(generation)),
            None => (database_handle()?, slot_generation),
        },
    };
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    std::thread::Builder::new()
        .name("inbox-verify".into())
        .spawn(move || {
            let _ = sender.send(test_inbox_connection_run(&tin, &db, generation));
        })
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(async move { finish_room_thread(generation, receiver, "verify thread failed").await })
}

fn check_inbox_now(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let tin = arguments.string(0)?.to_owned();
    // X4/F4: the handle and the generation are one read of the slot; a switch between two reads
    // would write this thread's result into the wrong room as "not stale".
    let snap = crate::session::snapshot();
    let slot_generation = snap.room.as_ref().map(|(_, generation, _, _)| *generation);
    let (db, generation) = match crate::bir_module::thread_slot_handle()? {
        Some(handle) => (handle, None),
        None => match snap.room {
            Some((handle, generation, _, _)) => (handle, Some(generation)),
            None => (database_handle()?, slot_generation),
        },
    };
    let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
    // The account file and device keys live beside the database the caller named.
    // Feed access on this new thread must inherit those names exactly.
    let database = bir_core::db::capture_database_path_override();
    let device = bir_core::platform::capture_device_dir_override();
    std::thread::Builder::new()
        .name("inbox-check".into())
        .spawn(move || {
            let _ = sender
                .send(database.run(move || device.run(move || check_inbox_now_run(&tin, &db))));
        })
        .map_err(|error| HostError::new(error.to_string()))?;
    Ok(async move { finish_room_thread(generation, receiver, "inbox check thread failed").await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bir_module::use_ephemeral_database;
    use serde_json::json;

    const ROOT: &str = "123456788";
    const HEAD: &str = "12345678800000";

    fn args(values: Vec<Value>) -> HostArguments {
        HostArguments::new(values.into_iter().map(crate::bir_module::json))
    }

    fn call(
        function: fn(&HostArguments) -> HostResult,
        values: Vec<Value>,
    ) -> Result<Value, String> {
        function(&args(values))
            .map(|value| to_json(&value))
            .map_err(|error| error.message().to_string())
    }

    fn ok(function: fn(&HostArguments) -> HostResult, values: Vec<Value>) -> Value {
        call(function, values).unwrap()
    }

    /// Fresh database with "Example Trading Corp" and its head office.
    fn setup() -> Value {
        use_ephemeral_database();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "123-456-788",
                "name": "Example Trading Corp",
                "taxpayer_type": "Corporation",
                "head_office": {
                    "rdo_code": "040",
                    "registered_address": "1 Example Street, Pasig",
                    "zip_code": "1600",
                    "phone": "0280000000",
                    "email": "office@example.com"
                }
            })],
        )
    }

    fn add_branch(code: &str) -> Value {
        ok(
            create_branch,
            vec![
                json!(ROOT),
                json!({"branch_code": code, "name": "Example Store", "fields": {"zip_code": "1700"}}),
            ],
        )
    }

    /// A saved Draft 2551Q return for the head office in `quarter`.
    fn save_return(quarter: u8) -> i64 {
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            let mut draft =
                bir_core::forms::Form2551QDraft::new_from_profile(&profile, 2026, quarter);
            draft.item_13_election = bir_core::forms::form_2551q::Item13Election::Graduated;
            Ok(db.save_2551q_draft(&draft).unwrap())
        })
        .unwrap()
    }

    /// A non-dry-run Submitted 2551Q for `tin` with `email` in its
    /// submission filename.
    fn stage_submitted_return_for(tin: &str, quarter: u8, email: String) -> String {
        with_database(|db| {
            let mut profile = db.get_profile(tin).unwrap().expect("profile");
            profile.email = email.clone();
            let profile = db.save_profile(profile).expect("fixture profile");
            let mut typed =
                bir_core::forms::Form2551QDraft::new_from_profile(&profile, 2026, quarter);
            typed.item_13_election = bir_core::forms::form_2551q::Item13Election::NotApplicable;
            typed.transition_to_queued().unwrap_or_else(|errors| {
                panic!("the fixture return should queue: {errors:?}");
            });
            let id = db
                .save_queued_2551q_draft_and_election(&typed)
                .expect("queued fixture return");
            typed.id = Some(id);
            let filename = typed.default_submission_filename();
            bir_core::test_fixtures::stage_submitted_2551q_for_test(
                db,
                &typed.tin,
                typed.taxable_year,
                typed.quarter,
                filename.clone(),
                "receipt".into(),
                format!("ticket-{quarter}"),
            )
            .expect("submitted fixture return");
            Ok(filename)
        })
        .unwrap()
    }

    /// A non-dry-run Submitted 2551Q for the head office with `email` in its
    /// submission filename.
    fn stage_submitted_return(quarter: u8, email: String) -> String {
        stage_submitted_return_for(HEAD, quarter, email)
    }

    /// A non-dry-run feed-path Submitted 2551Q for the head office.
    fn stage_feed_path_return() {
        let filename = stage_submitted_return(2, format!("{ROOT}@buwiz.com"));
        assert!(bir_core::confirmations::feed_path_submission_filename(
            &filename
        ));
    }

    fn create_with(tin_root: &str) -> Result<Value, String> {
        use_ephemeral_database();
        call(
            create_taxpayer,
            vec![
                json!({"tin_root": tin_root, "name": "Juana Santos", "taxpayer_type": "Individual", "head_office": {}}),
            ],
        )
    }

    /// The screen gets the copy state exactly as the account answered it
    /// (wire shape, masked hints only) and the My TINs link only with a copy.
    #[test]
    fn the_screen_copy_fields_follow_the_stored_copy_and_the_link_is_only_with_one() {
        bir_core::test_env::with_var(
            bir_core::cloud_account::ENV_ACCOUNT_URL,
            Some(bir_core::bir_submit::tins::ACCOUNT_SITE),
            screen_copy_fields_follow_the_stored_copy,
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_my_tins_link_is_pinned_to_its_configured_account_origin() {
        for (account, kept) in [
            ("http://127.0.0.1:3008", "http://127.0.0.1:3008/tins"),
            ("http://localhost:3008/", "http://localhost:3008/tins"),
            (
                "https://account.buwiz.com",
                "https://account.buwiz.com/tins",
            ),
        ] {
            assert_eq!(
                crate::tax_profile_module::my_tins_url_for(account).as_deref(),
                Some(kept),
                "{account}"
            );
        }
        for refused in ["https://user@account.buwiz.com", "not a url"] {
            assert_eq!(
                crate::tax_profile_module::my_tins_url_for(refused),
                None,
                "{refused}"
            );
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_registry_configured_mock_origin_gives_a_my_tins_link_without_a_process_variable() {
        const CHILD: &str = "BIR_APP_CONFIG_ACCOUNT_CHILD";
        const TEST: &str = "tax_profile_module::tests::the_registry_configured_mock_origin_gives_a_my_tins_link_without_a_process_variable";
        if bir_core::test_env::var_os(CHILD).is_none() {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", TEST, "--nocapture"])
                .env(CHILD, "1")
                .env_remove(bir_core::cloud_account::ENV_ACCOUNT_URL);
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        assert!(
            bir_core::test_env::var_os(bir_core::cloud_account::ENV_ACCOUNT_URL).is_none(),
            "the child runs without the process variable"
        );
        bir_core::config::force(
            bir_core::cloud_account::ENV_ACCOUNT_URL,
            Some("http://127.0.0.1:3008"),
        );
        assert_eq!(
            crate::tax_profile_module::my_tins_url().as_deref(),
            Some("http://127.0.0.1:3008/tins")
        );
    }

    fn screen_copy_fields_follow_the_stored_copy() {
        setup();
        let built = crate::tax_profile_module::my_tins_url()
            .expect("the configured account site gives a pinned My TINs link");
        assert!(
            bir_core::bir_submit::tins::pinned_account_url(&built).is_some(),
            "the My TINs link is pinned to the account site exactly as a row's action_url is"
        );
        let read = || {
            let value = ok(get_taxpayer, vec![json!(ROOT)]);
            let branches = value["branches"].as_array().unwrap().clone();
            branches
                .into_iter()
                .find(|branch| branch["tin"].as_str() == Some(HEAD))
                .unwrap()
        };
        let head = read();
        assert_eq!(head["copy"], Value::Null);
        assert_eq!(head["copy_my_tins_url"], Value::Null);

        with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().unwrap();
            profile.confirmation_email = Some("123456788@buwiz.com".into());
            profile.copy = Some(bir_core::bir_submit::TinCopy::Waiting {
                hint: "n***@example.com".into(),
                effective_at: 1_796_947_200,
                current_hint: Some("r***@example.com".into()),
            });
            db.save_profile(profile).unwrap();
            Ok(())
        })
        .unwrap();
        let head = read();
        assert_eq!(
            head["copy"],
            json!({
                "state": "waiting",
                "hint": "n***@example.com",
                "effective_at": 1_796_947_200,
                "current_hint": "r***@example.com"
            })
        );
        assert_eq!(head["copy_my_tins_url"].as_str(), Some(built.as_str()));

        with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().unwrap();
            profile.copy = None;
            db.save_profile(profile).unwrap();
            Ok(())
        })
        .unwrap();
        let head = read();
        assert_eq!(head["copy"], Value::Null);
        assert_eq!(
            head["copy_my_tins_url"],
            Value::Null,
            "no copy, no link, even with the Buwiz address still on the row"
        );
    }

    #[test]
    fn a_practice_account_verification_refusal_is_local_and_uses_the_server_sentence() {
        let refusal = practice_verification_refusal(true).expect("a practice account is refused");
        assert_eq!(
            refusal.message(),
            "This is a practice account: Buwiz never reviews its papers."
        );
        assert!(practice_verification_refusal(false).is_none());
    }

    #[test]
    fn verification_reread_error_keeps_ban_and_rate_limit_codes() {
        let banned = verification_reread_error(TinsError::Banned);
        assert_eq!(banned.code(), "account_banned");
        assert_eq!(banned.to_string(), "This Buwiz account is banned.");
        let limited = verification_reread_error(TinsError::RateLimited { until: 123 });
        assert_eq!(limited.code(), "rate_limited");
        assert_eq!(
            limited.to_string(),
            "Buwiz asked to wait before your TINs are read again."
        );
    }

    #[test]
    fn verification_setup_refuses_a_kind_outside_the_real_api() {
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|_mock| {
            let png = data_encoding::BASE64.encode(b"\x89PNG\r\n\x1a\n");
            let error = call_verb(
                "create_verify_tin",
                vec![
                    json!("00012345300000"),
                    json!({
                        "business": false,
                        "papers": [{"kind":"../selfie","filename":"id.png","content_type":"image/png","data_base64":png}],
                    }),
                ],
            )
            .expect_err("an unknown paper kind is refused");
            assert_eq!(error, "This paper does not belong to TIN verification.");
            let error = call_verb(
                "create_verification_handoff",
                vec![
                    json!("00012345300000"),
                    json!({"business": false, "kinds": ["selfie", "selfie/../../x"]}),
                ],
            )
            .expect_err("an unknown hand-off kind is refused");
            assert_eq!(error, "This paper does not belong to TIN verification.");
        });
    }

    /// A phone hand-off row is keyed to the TIN it was opened for. If the
    /// person edits the TIN afterwards, that row must not be sent for review:
    /// the new TIN gets its own row instead.
    #[test]
    fn create_verify_never_uses_a_handoff_row_of_another_tin() {
        use bir_core::mock_account::TinState;
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            let wrong_row = mock.add_tin(email, "123-456-788-00000", TinState::Unverified);
            let png = data_encoding::BASE64.encode(b"\x89PNG\r\n\x1a\n");
            let paper = |kind: &str| json!({"kind": kind, "filename": format!("{kind}.png"), "content_type": "image/png", "data_base64": png});
            let row = call_verb(
                "create_verify_tin",
                vec![
                    json!("00012345300000"),
                    json!({
                        "business": false,
                        "profile_id": wrong_row,
                        "papers": [paper("tin_id"), paper("selfie")],
                    }),
                ],
            )
            .unwrap_or_else(|error| panic!("create_verify_tin failed: {error}"));
            assert_eq!(row["tin_root"], "000123453");
            assert_eq!(row["status"], "pending");
            let rows = mock.tins_of(email);
            assert!(
                !rows.iter().any(|(_, tin, _, _)| tin == "123-456-788-00000"),
                "the old TIN's hand-off row was removed with its papers"
            );
            let right = rows
                .iter()
                .find(|(_, tin, _, _)| tin == "000-123-453-00000")
                .expect("the edited TIN's row");
            assert_eq!(right.3, TinState::Pending);
        });
    }

    fn sharing_account_tin(key_digits: &str) -> AccountTin {
        AccountTin {
            id: "row-1".into(),
            key: bir_core::bir_submit::TinKey::parse(key_digits).unwrap(),
            registered_name: "Example Taxpayer".into(),
            status: bir_core::bir_submit::TinStatus::Unverified,
            can_send: false,
            next: Next::Wait,
            message: None,
            test_only: false,
            reasons: vec![],
            note: None,
            action_url: None,
            owned_elsewhere: true,
            access_request: None,
            shared: None,
            details: None,
            details_version: None,
            details_updated_at: None,
            confirmation_email: None,
            copy: None,
        }
    }

    fn access_request(
        state: AccessRequestState,
        answered_at: Option<i64>,
    ) -> Option<bir_core::bir_submit::tins::AccessRequest> {
        Some(bir_core::bir_submit::tins::AccessRequest {
            state,
            asked_at: Some(100),
            answered_at,
        })
    }

    /// The one share word the screens and Queue consume: every server state,
    /// including expired, taken-back and unknown ones, lands in the table.
    #[test]
    fn the_share_word_covers_every_row_state() {
        use bir_core::bir_submit::tins::{ShareRole, SharedAccess};
        let now = 1_000_000;
        let mut row = sharing_account_tin("00012345300000");
        assert_eq!(tin_share_state(&row, now), "can_ask");
        row.owned_elsewhere = false;
        assert_eq!(tin_share_state(&row, now), "none");
        row.owned_elsewhere = true;

        for state in [
            AccessRequestState::Expired,
            AccessRequestState::Other("taken_back".into()),
            AccessRequestState::Other("a_future_state".into()),
        ] {
            row.access_request = access_request(state, Some(200));
            assert_eq!(tin_share_state(&row, now), "can_ask");
        }

        row.access_request = access_request(AccessRequestState::Open, None);
        assert_eq!(tin_share_state(&row, now), "asked");
        row.access_request = access_request(AccessRequestState::Declined, Some(now - 6 * 86_400));
        assert_eq!(tin_share_state(&row, now), "declined");
        assert_eq!(tin_ask_again_at(&row), Some(now + 86_400));
        row.access_request = access_request(AccessRequestState::Declined, Some(now - 8 * 86_400));
        assert_eq!(tin_share_state(&row, now), "can_ask");

        for state in [AccessRequestState::View, AccessRequestState::File] {
            row.access_request = access_request(state, Some(200));
            assert_eq!(tin_share_state(&row, now), "ended");
            assert_eq!(
                tin_share_note(tin_share_state(&row, now)),
                Some(bir_core::bir_submit::wire::SHARE_ENDED_MESSAGE)
            );
        }

        row.shared = Some(SharedAccess {
            role: ShareRole::View,
            since: Some(300),
        });
        assert_eq!(tin_share_state(&row, now), "view");
        assert_eq!(
            tin_share_note("view"),
            Some(bir_core::bir_submit::wire::VIEW_ONLY_MESSAGE)
        );
        row.shared = Some(SharedAccess {
            role: ShareRole::Other("future".into()),
            since: Some(300),
        });
        assert_eq!(tin_share_state(&row, now), "view");
        row.shared = Some(SharedAccess {
            role: ShareRole::File,
            since: Some(300),
        });
        row.can_send = false;
        assert_eq!(tin_share_state(&row, now), "held");
        assert_eq!(tin_share_note("held"), Some(HELD_SHARE_MESSAGE));
        row.can_send = true;
        assert_eq!(tin_share_state(&row, now), "full");
        assert_eq!(tin_share_note("full"), None);
        assert_eq!(tin_status_row(&row, false, 7)["can_send"], true);
    }

    /// The request's masked TIN attaches a registered name only when exactly
    /// one own row has those visible digits.
    #[test]
    fn masked_tin_matching_needs_exactly_one_own_row() {
        let rows = vec![
            sharing_account_tin("00012345300000"),
            sharing_account_tin("00099945300000"),
        ];
        assert!(matching_access_row(&rows[..1], "***-***-453-00000").is_some());
        assert!(matching_access_row(&rows, "***-***-453-00000").is_none());
        assert!(matching_access_row(&rows[..1], "***-***-999-00000").is_none());
        assert!(matching_access_row(&rows[..1], "not masked").is_none());
    }

    /// Ask-to-file and the owner's list/answer calls pass through the host,
    /// and the one matching own row names the TIN in the request list.
    #[test]
    fn sharing_host_asks_to_file() {
        use bir_core::mock_account::TinState;
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            let tin = "000-123-453-00000";
            mock.add_tin("owner@example.test", tin, TinState::Approved);
            let asker_row = mock.add_tin(email, tin, TinState::Unverified);
            let listed = call_verb("account_tins", vec![json!(0)]).unwrap();
            let row = listed["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["tin_root"] == "000123453")
                .unwrap();
            assert_eq!(row["share"], "can_ask");
            assert_eq!(row["profile_id"], asker_row);
            let asked = call_verb("ask_to_file", vec![json!(asker_row)]).unwrap();
            assert_eq!(asked["state_changed"], false);
            assert_eq!(asked["request"]["state"], "open");
        });
    }

    /// The same loopback account can act as the owner: the test control adds
    /// an asker and leaves an open request on the signed-in row.
    #[test]
    fn sharing_host_lists_and_answers_owner_requests() {
        use bir_core::mock_account::TinState;
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            let tin = "000-123-453-00000";
            mock.add_tin(email, tin, TinState::Approved);
            call_verb(
                "test_sharing",
                vec![
                    json!("00012345300000"),
                    json!("ask"),
                    json!("asker@example.test"),
                ],
            )
            .unwrap();
            let listed = call_verb("account_access_requests", vec![]).unwrap();
            assert_eq!(listed["requests"].as_array().unwrap().len(), 1);
            let request = &listed["requests"][0];
            assert_eq!(request["requester_email"], "asker@example.test");
            assert_eq!(request["tin_masked"], "***-***-453-00000");
            assert_eq!(request["tin_root"], "000123453");
            assert_eq!(request["branch"], "00000");
            assert_eq!(request["registered_name"], "SYNTHETIC TAXPAYER");
            let id = request["id"].as_str().unwrap().to_owned();
            let answered =
                call_verb("answer_access_request", vec![json!(id), json!("decline")]).unwrap();
            assert_eq!(answered["state"], "declined");
            let listed = call_verb("account_access_requests", vec![]).unwrap();
            assert_eq!(listed["requests"].as_array().unwrap().len(), 0);
        });
    }

    /// Unreadable invite rows are counted and the host answer carries the
    /// exact sentence the invites screen shows, while readable invites still list.
    #[test]
    fn account_invites_counts_unreadable_rows_for_the_screen() {
        let _turn = crate::open_room::room_test_turn();
        setup();
        against_the_account(|mock| {
            let email = "filer@example.test";
            mock.add_invite_row(email, json!({"registered_name":"missing its id"}));
            mock.add_invite_row(email, json!({"id":"invite-1"}));
            let read = call_verb("account_invites", vec![])
                .unwrap_or_else(|error| panic!("account_invites failed: {error}"));
            assert_eq!(read["unreadable_count"], 1);
            assert_eq!(read["unreadable_notice"], "Some invites could not be read.");
            assert_eq!(read["invites"][0]["id"], "invite-1");
        });
    }

    /// A failed first list read does not turn an already-added row into a
    /// failed verify: the create refusal asks for the list again and the row
    /// it finds is used.
    #[test]
    fn create_verify_uses_the_already_added_row_after_a_list_read_failure() {
        use bir_core::mock_account::TinState;
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            mock.add_tin(email, "000-123-453-00000", TinState::Unverified);
            mock.fail_tax_profile_reads(1);
            let png = data_encoding::BASE64.encode(b"\x89PNG\r\n\x1a\n");
            let paper = |kind: &str| json!({"kind": kind, "filename": format!("{kind}.png"), "content_type": "image/png", "data_base64": png});
            let row = call_verb(
                "create_verify_tin",
                vec![
                    json!("00012345300000"),
                    json!({
                        "business": false,
                        "papers": [paper("tin_id"), paper("selfie")],
                    }),
                ],
            )
            .unwrap_or_else(|error| panic!("create_verify_tin failed: {error}"));
            assert_eq!(row["status"], "pending");
            assert_eq!(mock.tax_profile_posts(), 1);
            let rows = mock.tins_of(email);
            let right = rows
                .iter()
                .find(|(_, tin, _, _)| tin == "000-123-453-00000")
                .expect("the already-added row");
            assert_eq!(right.3, TinState::Pending);
        });
    }

    /// If the right TIN's row cannot be created, the old hand-off row is not
    /// deleted: the person keeps the papers they already sent.
    #[test]
    fn create_verify_keeps_the_old_row_when_the_new_row_cannot_be_created() {
        use bir_core::mock_account::{MAX_UNVERIFIED, TinState};
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            let wrong_row = mock.add_tin(email, "123-456-788-00000", TinState::Unverified);
            for n in 0..(MAX_UNVERIFIED - 1) {
                let root = format!("000200{n:03}");
                let tin = format!("{}-{}-{}-00000", &root[..3], &root[3..6], &root[6..9]);
                mock.add_tin(email, &tin, TinState::Unverified);
            }
            let png = data_encoding::BASE64.encode(b"\x89PNG\r\n\x1a\n");
            let paper = |kind: &str| json!({"kind": kind, "filename": format!("{kind}.png"), "content_type": "image/png", "data_base64": png});
            let error = call_verb(
                "create_verify_tin",
                vec![
                    json!("00012345300000"),
                    json!({
                        "business": false,
                        "profile_id": wrong_row,
                        "papers": [paper("tin_id"), paper("selfie")],
                    }),
                ],
            )
            .expect_err("the full unverified list refuses the new row");
            assert_eq!(
                error,
                format!(
                    "You have {MAX_UNVERIFIED} TINs waiting to be verified. Verify or remove some first."
                )
            );
            let rows = mock.tins_of(email);
            assert!(
                rows.iter().any(|(_, tin, _, _)| tin == "123-456-788-00000"),
                "the old row was deleted although its replacement was never created"
            );
            assert!(
                !rows.iter().any(|(_, tin, _, _)| tin == "000-123-453-00000"),
                "the refused create still made the new row"
            );
        });
    }

    /// If the new row exists but the old row cannot be deleted, both rows
    /// remain visible and the new one is not sent for review.
    #[test]
    fn create_verify_leaves_both_rows_when_the_old_row_cannot_be_deleted() {
        use bir_core::mock_account::TinState;
        let _turn = crate::open_room::room_test_turn();
        setup();
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            let wrong_row = mock.add_tin(email, "123-456-788-00000", TinState::Approved);
            let png = data_encoding::BASE64.encode(b"\x89PNG\r\n\x1a\n");
            let paper = |kind: &str| json!({"kind": kind, "filename": format!("{kind}.png"), "content_type": "image/png", "data_base64": png});
            let error = call_verb(
                "create_verify_tin",
                vec![
                    json!("00012345300000"),
                    json!({
                        "business": false,
                        "profile_id": wrong_row,
                        "papers": [paper("tin_id"), paper("selfie")],
                    }),
                ],
            )
            .expect_err("the active old row refuses deletion");
            assert_eq!(error, "This TIN cannot be removed while it is active.");
            let rows = mock.tins_of(email);
            assert!(
                rows.iter().any(|(_, tin, _, _)| tin == "123-456-788-00000"),
                "the undeletable old row disappeared"
            );
            let right = rows
                .iter()
                .find(|(_, tin, _, _)| tin == "000-123-453-00000")
                .expect("the new row was created before the deletion");
            assert_eq!(right.3, TinState::Unverified);
        });
    }

    #[test]
    fn create_taxpayer_refuses_a_client_session() {
        use_ephemeral_database();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
        let error = call(
            create_taxpayer,
            vec![
                json!({"tin_root": "000-123-453", "name": "Juana Santos", "taxpayer_type": "Individual", "head_office": {}}),
            ],
        )
        .unwrap_err();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(error, crate::client_session::ADD_PROFILE_REFUSED);
        let exists =
            with_database(|db| Ok(db.get_taxpayer("000123453").map_err(host_error)?.is_some()))
                .unwrap();
        assert!(!exists, "a refused create added the taxpayer");
    }

    #[test]
    fn create_branch_refuses_a_client_session() {
        setup();
        with_database(|db| crate::client_session::record_taxpayer_sign_in(db, ROOT)).unwrap();
        let error = call(
            create_branch,
            vec![
                json!(ROOT),
                json!({"branch_code": "00002", "name": "Example Store", "fields": {"zip_code": "1700"}}),
            ],
        )
        .unwrap_err();
        with_database(|db| crate::client_session::clear_taxpayer_sign_in(db)).unwrap();
        assert_eq!(error, crate::client_session::ADD_PROFILE_REFUSED);
        let branches = with_database(|db| {
            Ok(db
                .get_taxpayer(ROOT)
                .map_err(host_error)?
                .map(|taxpayer| taxpayer.branches.len())
                .unwrap_or(0))
        })
        .unwrap();
        assert_eq!(branches, 1, "a refused create added the branch profile");
    }

    #[test]
    fn a_tin_that_passes_the_official_check_digit_is_created() {
        assert!(
            create_with("000-123-453").is_ok(),
            "{:?}",
            create_with("000-123-453")
        );
    }

    #[test]
    fn a_tin_one_digit_wrong_is_refused_with_what_to_do() {
        let err = create_with("000-123-454").unwrap_err();
        assert!(
            err.contains("fails the official check digit") && err.contains("type it again"),
            "{err}"
        );
    }

    #[test]
    fn a_tin_two_digits_swapped_is_refused() {
        // 000-123-453 with two neighboring digits transposed.
        assert!(create_with("000-123-543").is_err());
    }

    #[test]
    fn a_moved_digit_tin_the_burst_produced_passes_the_check_digit() {
        // 001-234-530 is what fast typing stored for 000-123-453 (one digit
        // moved to the end): a permutation, and a permutation can keep the
        // check digit valid. Nobody should believe this check catches the
        // burst; it catches misread and transposed digits only.
        assert!(create_with("001-234-530").is_ok());
    }

    #[test]
    fn a_wrong_digit_spaced_like_the_store_allows_is_still_refused() {
        let _turn = crate::open_room::room_test_turn();
        // The store's own normalization drops spaces as well as dashes, so
        // the check sees the same nine digits however they were spaced.
        for typed in ["000 123 454", " 000123454 ", "000-123 454"] {
            let err = create_with(typed).unwrap_err();
            assert!(
                err.contains("fails the official check digit"),
                "{typed}: {err}"
            );
        }
    }

    #[test]
    fn what_is_not_nine_digits_is_the_stores_own_refusal() {
        // A letter or a wrong length never reaches the digit check: the
        // store's parse already says what is wrong, more precisely.
        for typed in ["00012345X", "00012345", "0001234530"] {
            let err = create_with(typed).unwrap_err();
            assert!(err.contains("exactly 9 digits"), "{typed}: {err}");
            assert!(!err.contains("check digit"), "{typed}: {err}");
        }
    }

    #[test]
    fn a_tin_correction_checks_the_check_digit_too() {
        setup();
        let wrong = call(move_taxpayer_tin, vec![json!(ROOT), json!("000123454")]);
        assert!(
            wrong
                .unwrap_err()
                .contains("fails the official check digit")
        );
        let right = ok(move_taxpayer_tin, vec![json!(ROOT), json!("000123453")]);
        assert_eq!(right["tin_root"], "000123453");
    }

    #[test]
    fn create_taxpayer_returns_the_taxpayer_with_its_head_office() {
        let created = setup();
        assert_eq!(created["tin_root"], ROOT);
        assert_eq!(created["tin_display"], "123-456-788");
        assert_eq!(created["name"], "Example Trading Corp");
        assert_eq!(created["taxpayer_type"], "Corporation");
        let head = &created["branches"][0];
        assert_eq!(head["tin"], HEAD);
        assert_eq!(head["code"], "00000");
        assert_eq!(head["is_head_office"], true);
        assert_eq!(head["facts"]["rdo_code"], "040");
        assert_eq!(head["inherited"], json!([]));
        let again = call(
            create_taxpayer,
            vec![
                json!({"tin_root": ROOT, "name": "Other", "taxpayer_type": "Individual", "head_office": {}}),
            ],
        );
        assert!(again.unwrap_err().contains("already exists"));
    }

    #[test]
    fn list_taxpayers_lists_head_office_first() {
        setup();
        add_branch("00002");
        let listed = to_json(&list_taxpayers().unwrap());
        assert_eq!(listed.as_array().unwrap().len(), 1);
        let codes: Vec<&str> = listed[0]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|branch| branch["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, vec!["00000", "00002"]);
    }

    #[test]
    fn get_taxpayer_returns_null_when_missing() {
        setup();
        assert_eq!(
            ok(get_taxpayer, vec![json!(ROOT)])["name"],
            "Example Trading Corp"
        );
        assert_eq!(ok(get_taxpayer, vec![json!("987654321")]), Value::Null);
    }

    #[test]
    fn update_taxpayer_changes_name_and_type() {
        setup();
        let updated = ok(
            update_taxpayer,
            vec![
                json!(ROOT),
                json!({"name": "Example Trading Co.", "taxpayer_type": "Partnership"}),
            ],
        );
        assert_eq!(updated["name"], "Example Trading Co.");
        assert_eq!(updated["taxpayer_type"], "Partnership");
        assert_eq!(updated["branches"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn move_taxpayer_tin_moves_and_refuses_a_used_tin() {
        setup();
        add_branch("00001");
        let moved = ok(move_taxpayer_tin, vec![json!(ROOT), json!("987-654-321")]);
        assert_eq!(moved["tin_root"], "987654321");
        assert_eq!(moved["branches"][1]["tin"], "98765432100001");
        assert_eq!(ok(get_taxpayer, vec![json!(ROOT)]), Value::Null);

        ok(
            create_taxpayer,
            vec![
                json!({"tin_root": ROOT, "name": "Sample Holdings Inc", "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "1", "registered_address": "a", "zip_code": "1", "phone": "1", "email": "a@example.com"}}),
            ],
        );
        let refused = call(move_taxpayer_tin, vec![json!("987654321"), json!(ROOT)]);
        assert_eq!(
            refused.unwrap_err(),
            "TIN 123-456-788 is already used by Sample Holdings Inc"
        );
    }

    #[test]
    fn the_help_desk_root_is_refused_and_a_moved_owner_stays_the_admin() {
        let created = setup();
        assert_eq!(created["archived"], false);
        let reserved = "TIN 000-000-000 is reserved for the help desk admin.";
        let refused = call(
            create_taxpayer,
            vec![
                json!({"tin_root": "000-000-000", "name": "Help desk", "taxpayer_type": "Individual",
                "head_office": {}}),
            ],
        );
        assert_eq!(refused.unwrap_err(), reserved);
        let refused = call(move_taxpayer_tin, vec![json!(ROOT), json!("000000000")]);
        assert_eq!(refused.unwrap_err(), reserved);

        with_database(|db| {
            db.set_setting("access_mode", "solo").unwrap();
            db.set_setting("admin_tin_root", ROOT).unwrap();
            Ok(())
        })
        .unwrap();
        ok(move_taxpayer_tin, vec![json!(ROOT), json!("987654321")]);
        let admin_root = with_database(|db| Ok(db.get_setting("admin_tin_root").unwrap())).unwrap();
        assert_eq!(admin_root.as_deref(), Some("987654321"));
    }

    #[test]
    fn create_branch_inherits_unlisted_fields() {
        setup();
        let branch = add_branch("00001");
        assert_eq!(branch["tin"], "12345678800001");
        assert_eq!(branch["tin_display"], "123-456-788-00001");
        assert_eq!(branch["facts"]["zip_code"], "1700");
        assert_eq!(branch["facts"]["rdo_code"], "040");
        assert_eq!(
            branch["inherited"],
            json!(["rdo_code", "registered_address", "phone", "email"])
        );
        let bad = call(
            create_branch,
            vec![
                json!(ROOT),
                json!({"branch_code": "00002", "name": "X", "fields": {"nickname": "y"}}),
            ],
        );
        assert!(bad.unwrap_err().contains("not a branch field"));
    }

    #[test]
    fn update_branch_overrides_and_inherits() {
        setup();
        add_branch("00001");
        let updated = ok(
            update_branch,
            vec![
                json!("12345678800001"),
                json!({"name": "Example Mall Store", "fields": {"rdo_code": "050", "zip_code": null}}),
            ],
        );
        assert_eq!(updated["name"], "Example Mall Store");
        assert_eq!(updated["facts"]["rdo_code"], "050");
        assert_eq!(updated["facts"]["zip_code"], "1600");
        let inherited = updated["inherited"].as_array().unwrap();
        assert!(inherited.contains(&json!("zip_code")));
        assert!(!inherited.contains(&json!("rdo_code")));
    }

    #[test]
    fn move_branch_code_rekeys_the_branch() {
        setup();
        add_branch("00001");
        add_branch("00003");
        let moved = ok(
            move_branch_code,
            vec![json!("12345678800001"), json!("00005")],
        );
        assert_eq!(moved["tin"], "12345678800005");
        assert_eq!(moved["code"], "00005");
        assert_eq!(
            call(
                move_branch_code,
                vec![json!("12345678800005"), json!("00003")]
            )
            .unwrap_err(),
            "Branch 00003 already exists."
        );
        assert_eq!(
            call(move_branch_code, vec![json!("12345678800005"), json!("12")]).unwrap_err(),
            "Branch code is 5 digits, like 00001."
        );
    }

    #[test]
    fn suggest_next_branch_code_follows_the_highest() {
        setup();
        assert_eq!(ok(suggest_next_branch_code, vec![json!(ROOT)]), "00001");
        add_branch("00004");
        assert_eq!(ok(suggest_next_branch_code, vec![json!(ROOT)]), "00005");
    }

    #[test]
    fn tax_year_bounds_are_2010_to_next_year() {
        use chrono::Datelike;
        let bounds = to_json(&tax_year_bounds_fn().unwrap());
        assert_eq!(bounds["min"], 2010);
        assert_eq!(bounds["max"], chrono::Local::now().year() + 1);
    }

    #[test]
    fn list_tax_years_is_oldest_first() {
        setup();
        assert_eq!(ok(list_tax_years, vec![json!(HEAD)]), json!([]));
        ok(add_tax_year, vec![json!(HEAD), json!(2025), json!(false)]);
        ok(add_tax_year, vec![json!(HEAD), json!(2023), json!(false)]);
        assert_eq!(ok(list_tax_years, vec![json!(HEAD)]), json!([2023, 2025]));
    }

    #[test]
    fn add_tax_year_copies_the_latest_year_and_enforces_the_bound() {
        setup();
        let first = ok(add_tax_year, vec![json!(HEAD), json!(2024), json!(true)]);
        assert_eq!(
            first,
            json!({"year": 2024, "copied_from": null, "forms": []})
        );
        ok(
            set_yearly_forms,
            vec![json!(HEAD), json!(2024), json!(["2551Q", "0605"])],
        );
        let second = ok(add_tax_year, vec![json!(HEAD), json!(2025), json!(true)]);
        assert_eq!(
            second,
            json!({"year": 2025, "copied_from": 2024, "forms": ["0605", "2551Q"]})
        );
        let max = tax_year_bounds().1;
        assert_eq!(
            call(add_tax_year, vec![json!(HEAD), json!(max + 1), json!(true)]).unwrap_err(),
            format!("Choose a tax year from 2010 to {max}.")
        );
        assert!(
            call(add_tax_year, vec![json!(HEAD), json!(2025), json!(false)])
                .unwrap_err()
                .contains("already has tax year 2025")
        );
    }

    #[test]
    fn yearly_forms_reads_the_active_list() {
        setup();
        assert_eq!(ok(yearly_forms, vec![json!(HEAD), json!(2026)]), json!([]));
        ok(
            set_yearly_forms,
            vec![json!(HEAD), json!(2026), json!(["1601C"])],
        );
        assert_eq!(
            ok(yearly_forms, vec![json!(HEAD), json!(2026)]),
            json!(["1601C"])
        );
    }

    #[test]
    fn set_yearly_forms_reports_added_and_removed() {
        setup();
        ok(
            set_yearly_forms,
            vec![json!(HEAD), json!(2026), json!(["2551Q", "1601C"])],
        );
        let change = ok(
            set_yearly_forms,
            vec![json!(HEAD), json!(2026), json!(["2551Q", "0619E", "1701Q"])],
        );
        assert_eq!(
            change,
            json!({"added": ["0619E", "1701Q"], "removed": ["1601C"], "forms": ["0619E", "1701Q", "2551Q"]})
        );
        assert!(
            call(set_yearly_forms, vec![json!(HEAD), json!(2009), json!([])])
                .unwrap_err()
                .starts_with("Choose a tax year from 2010 to ")
        );
    }

    #[test]
    fn setups_follow_the_taxpayer_type_and_round_trip_through_the_host() {
        setup();
        let listed = ok(list_setups, vec![json!("Corporation")]);
        let ids: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|setup| setup["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "vat_business_corporation",
                "corporation_non_vat",
                "employer"
            ]
        );
        assert_eq!(listed[0]["name"], "VAT business");
        assert_eq!(listed[0]["forms"], json!(["2550Q", "1702Q", "1702RT"]));
        assert_eq!(listed[0]["built_in"], true);
        assert_eq!(listed[2]["adds_forms"], true);
        assert!(
            call(list_setups, vec![json!("Robot")])
                .unwrap_err()
                .contains("not a taxpayer type")
        );

        let applied = ok(
            apply_setup,
            vec![json!(HEAD), json!(2026), json!("corporation_non_vat")],
        );
        assert_eq!(applied["forms"], json!(["1702Q", "1702RT", "2551Q"]));
        assert_eq!(applied["set"], json!(["tax_classification"]));
        assert_eq!(applied["kept"], json!([]));
        let added = ok(
            apply_setup,
            vec![json!(HEAD), json!(2026), json!("employer"), json!(false)],
        );
        assert_eq!(
            added["forms"],
            json!(["1601C", "1604C", "1702Q", "1702RT", "2551Q"])
        );

        ok(
            set_year_facts,
            vec![json!(HEAD), json!(2026), json!({"eopt_tier": "Medium"})],
        );
        let saved = ok(
            save_setup,
            vec![json!(HEAD), json!(2026), json!("Our shop")],
        );
        assert_eq!(saved["name"], "Our shop");
        assert_eq!(saved["built_in"], false);
        assert_eq!(saved["facts"]["eopt_tier"], "Medium");
        assert_eq!(saved["facts"]["business_start_date"], Value::Null);
        let id = saved["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("user-"));

        ok(
            set_year_facts,
            vec![json!(HEAD), json!(2026), json!({"eopt_tier": "Large"})],
        );
        let kept = ok(apply_setup, vec![json!(HEAD), json!(2026), json!(&id)]);
        assert_eq!(kept["kept"], json!(["eopt_tier"]), "asks before replacing");
        let replaced = ok(
            apply_setup,
            vec![json!(HEAD), json!(2026), json!(&id), json!(true)],
        );
        assert_eq!(replaced["set"], json!(["eopt_tier"]));

        add_branch("00001");
        let copied = ok(
            copy_setup_from,
            vec![json!(HEAD), json!("12345678800001"), json!(2026)],
        );
        assert_eq!(
            copied["forms"],
            json!(["1601C", "1604C", "1702Q", "1702RT", "2551Q"])
        );
        assert_eq!(copied["templates_copied"], json!([]));

        assert_eq!(ok(delete_setup, vec![json!(&id)]), json!(true));
        assert!(
            call(delete_setup, vec![json!("employer")])
                .unwrap_err()
                .contains("built-in")
        );
    }

    #[test]
    fn list_form_templates_counts_kept_answers() {
        setup();
        assert_eq!(ok(list_form_templates, vec![json!(HEAD)]), json!([]));
        save_return(1);
        ok(
            create_template_from_latest,
            vec![json!(HEAD), json!("2551Q")],
        );
        let listed = ok(list_form_templates, vec![json!(HEAD)]);
        assert_eq!(listed[0]["form_code"], "2551Q");
        assert!(listed[0]["answers_kept"].as_f64().unwrap() >= 1.0);
        assert_eq!(listed[0]["marked"], 0);
    }

    #[test]
    fn create_template_from_latest_needs_a_return() {
        setup();
        assert_eq!(
            call(
                create_template_from_latest,
                vec![json!(HEAD), json!("2551Q")]
            )
            .unwrap_err(),
            "Open and save a 2551Q return first. The template starts from its answers."
        );
        let id = save_return(1);
        let template = ok(
            create_template_from_latest,
            vec![json!(HEAD), json!("2551Q")],
        );
        assert_eq!(template["source"], format!("return:{id}"));
        // Update replaces, it never adds a second template.
        ok(
            create_template_from_latest,
            vec![json!(HEAD), json!("2551Q")],
        );
        assert_eq!(
            ok(list_form_templates, vec![json!(HEAD)])
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn create_template_from_return_uses_the_chosen_return() {
        setup();
        let chosen = save_return(1);
        save_return(2);
        let template = ok(create_template_from_return, vec![json!(chosen)]);
        assert_eq!(template["form_code"], "2551Q");
        assert_eq!(template["source"], format!("return:{chosen}"));
        assert!(
            call(create_template_from_return, vec![json!(999_999)])
                .unwrap_err()
                .contains("No return with id 999999")
        );
    }

    #[test]
    fn set_template_stop_takes_true_false_and_null_on_any_form() {
        setup();
        let stop = |key: &str, on: Value| {
            ok(
                set_template_stop,
                vec![json!(HEAD), json!("0619E"), json!(key), on],
            )
        };
        assert_eq!(
            ok(template_stops, vec![json!(HEAD), json!("0619E")]),
            Value::Null
        );
        let on = stop("frm0619E:txtTax14", json!(true));
        assert_eq!(on["stop_edits"], json!({"frm0619E:txtTax14": true}));
        assert_eq!(on["stops"], json!(["frm0619E:txtTax14"]));
        assert!(
            on["markable"]
                .as_array()
                .unwrap()
                .contains(&json!("frm0619E:txtTax14"))
        );
        let off = stop("frm0619E:txtTax14", json!(false));
        assert_eq!(off["stop_edits"], json!({"frm0619E:txtTax14": false}));
        assert_eq!(off["stops"], json!([]));
        let auto = stop("frm0619E:txtTax14", Value::Null);
        assert_eq!(auto["stop_edits"], json!({}));
        // The older page's reader still answers for the template made.
        let stops = ok(template_stops, vec![json!(HEAD), json!("0619E")]);
        assert_eq!(stops["stops"], json!([]));
        assert!(
            call(
                set_template_stop,
                vec![
                    json!(HEAD),
                    json!("0619E"),
                    json!("frm0619E:txtTax14"),
                    json!("yes")
                ]
            )
            .is_err()
        );
        let listed = ok(list_form_templates, vec![json!(HEAD)]);
        assert_eq!(listed[0]["form_code"], "0619E");
        assert_eq!(listed[0]["marked"], 0);
    }

    #[test]
    fn delete_form_template_reports_whether_one_existed() {
        setup();
        save_return(1);
        ok(
            create_template_from_latest,
            vec![json!(HEAD), json!("2551Q")],
        );
        assert_eq!(
            ok(delete_form_template, vec![json!(HEAD), json!("2551Q")]),
            true
        );
        assert_eq!(
            ok(delete_form_template, vec![json!(HEAD), json!("2551Q")]),
            false
        );
    }

    #[test]
    fn reference_lists_carry_codes_and_places() {
        let rdos = to_json(&list_rdos().unwrap());
        let rdos = rdos.as_array().unwrap();
        assert!(rdos.iter().any(|r| r["code"] == "040"));
        assert!(rdos.iter().all(|r| r["description"].is_string()));
        let zips = to_json(&list_zip_codes().unwrap());
        assert!(
            zips.as_array()
                .unwrap()
                .iter()
                .any(|z| z.as_str().unwrap().starts_with("1000 - "))
        );
    }

    // ---------- confirmation inbox ----------

    /// A `bir_poll_email <address>` job row like the submission flow creates.
    fn poll_job(email: &str) -> bir_core::db::Job {
        bir_core::db::Job {
            id: None,
            name: format!("Waiting for confirmation for {email}"),
            job_type: "System".to_string(),
            cron_expr: Some("0 * * * * *".to_string()),
            command: Some(format!("bir_poll_email {email}")),
            status: "Queued".to_string(),
            retries: 0,
            last_run_at: None,
            next_run_at: None,
            created_at: chrono::Utc::now().to_rfc3339(),
            output_log: None,
        }
    }

    #[test]
    fn inbox_state_defaults_for_a_new_taxpayer() {
        setup();
        let state = ok(inbox_state, vec![json!(HEAD)]);
        // The branch email is the default tracking mailbox.
        assert_eq!(state["tin"], HEAD);
        assert_eq!(state["inbox_email"], "office@example.com");
        assert_eq!(state["auth_method"], "AppPassword");
        assert_eq!(state["tracking_enabled"], false);
        assert_eq!(state["has_app_password"], false);
        assert_eq!(state["oauth_connected"], false);
        // Whether Google is offered is the build's fact (a client id and secret), not the profile's.
        assert_eq!(
            state["google_available"],
            bir_core::email::google_sign_in_available()
        );
        assert_eq!(state["still_pending"], false);
        assert_eq!(state["matching_tins"], json!([HEAD]));
        assert_eq!(state["last_check_at"], Value::Null);
    }

    #[test]
    fn set_inbox_app_password_persists_and_never_echoes_the_secret() {
        setup();
        let state = ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({
                    "imap_email": " receipts@example.com ",
                    "imap_host": "",
                    "app_password": "abcd efgh ijkl mnop"
                }),
            ],
        );
        assert_eq!(state["auth_method"], "AppPassword");
        assert_eq!(state["inbox_email"], "receipts@example.com");
        assert_eq!(state["imap_host"], "imap.gmail.com");
        assert_eq!(state["imap_port"], 993);
        assert_eq!(state["has_app_password"], true);
        let raw = serde_json::to_string(&state).unwrap();
        assert!(
            !raw.contains("abcdefghijklmnop"),
            "the stored secret must never leave the bridge: {raw}"
        );
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            // Spaces stripped exactly like the legacy Email Settings tab.
            assert_eq!(
                profile.imap_app_password.as_deref(),
                Some("abcdefghijklmnop")
            );
            assert_eq!(profile.imap_host, None);
            assert_eq!(
                profile.email_auth_method,
                bir_core::profile::EmailAuthMethod::AppPassword
            );
            Ok(())
        })
        .unwrap();

        // An omitted password keeps the stored one; an empty one is refused.
        let again = ok(
            set_inbox_app_password,
            vec![json!(HEAD), json!({"imap_email": "receipts@example.com"})],
        );
        assert_eq!(again["has_app_password"], true);
        let refused = call(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "x@y.z", "app_password": "   "}),
            ],
        );
        assert!(refused.unwrap_err().contains("app password is empty"));
        let refused = call(
            set_inbox_app_password,
            vec![json!(HEAD), json!({"imap_email": "   "})],
        );
        assert!(refused.unwrap_err().contains("inbox email"));
    }

    /// #611: saving credentials on one profile never copies them onto a sibling. In particular a sibling
    /// using another sign-in method or another IMAP server keeps exactly what it had.
    #[test]
    fn set_inbox_app_password_clears_google_without_copying_credentials_to_a_sibling() {
        setup();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "000-123-453", "name": "Sibling Corp", "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "040", "registered_address": "a", "zip_code": "1600",
                                "phone": "1", "email": "receipts@example.com"}
            })],
        );
        with_database(|db| {
            db.persist_google_oauth_for_inbox(
                "receipts@example.com",
                "access-old",
                "refresh-old",
                None,
            )
            .unwrap();
            let mut sibling = db.get_profile("00012345300000").unwrap().unwrap();
            sibling.email_auth_method = bir_core::profile::EmailAuthMethod::GoogleOAuth;
            sibling.imap_host = Some("imap.sibling.test".to_string());
            sibling.imap_port = Some(995);
            db.save_profile(sibling).unwrap();
            Ok(())
        })
        .unwrap();
        let state = ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.example.test", "imap_port": 993, "app_password": "fixture-password"}),
            ],
        );
        assert_eq!(state["oauth_connected"], false);
        with_database(|db| {
            assert!(
                db.inbox_oauth_tokens("receipts@example.com")
                    .unwrap()
                    .is_none()
            );
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            assert_eq!(
                profile.email_auth_method,
                bir_core::profile::EmailAuthMethod::AppPassword
            );
            assert_eq!(profile.imap_host.as_deref(), Some("imap.example.test"));
            assert_eq!(profile.imap_port, Some(993));
            assert_eq!(
                profile.imap_app_password.as_deref(),
                Some("fixture-password")
            );

            let sibling = db.get_profile("00012345300000").unwrap().unwrap();
            assert_eq!(
                sibling.email_auth_method,
                bir_core::profile::EmailAuthMethod::GoogleOAuth
            );
            assert_eq!(sibling.imap_host.as_deref(), Some("imap.sibling.test"));
            assert_eq!(sibling.imap_port, Some(995));
            assert_eq!(sibling.imap_app_password, None);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn set_inbox_app_password_requires_a_password_when_none_is_stored() {
        setup();
        let error = call(
            set_inbox_app_password,
            vec![json!(HEAD), json!({"imap_email": "receipts@example.com"})],
        )
        .unwrap_err();
        assert!(error.contains("Type the app password"), "{error}");
    }

    #[test]
    fn set_inbox_app_password_requires_the_password_again_when_the_server_or_port_changes() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.one.test", "imap_port": 993, "app_password": "fixture-password"}),
            ],
        );
        for input in [
            json!({"imap_email": "receipts@example.com", "imap_host": "imap.two.test", "imap_port": 993}),
            json!({"imap_email": "receipts@example.com", "imap_host": "imap.one.test", "imap_port": 995}),
        ] {
            let error = call(set_inbox_app_password, vec![json!(HEAD), input]).unwrap_err();
            assert!(error.contains("Type the app password again"), "{error}");
        }
    }

    #[test]
    fn set_inbox_app_password_persists_the_ssl_port_and_refuses_143() {
        setup();
        let refused = call(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.example.test", "imap_port": 143}),
            ],
        )
        .unwrap_err();
        assert!(
            refused.contains("use the provider's SSL/TLS port"),
            "{refused}"
        );

        let state = ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.example.test", "imap_port": 993, "app_password": "fixture-password"}),
            ],
        );
        assert_eq!(state["imap_host"], "imap.example.test");
        assert_eq!(state["imap_port"], 993);
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            assert_eq!(profile.imap_host.as_deref(), Some("imap.example.test"));
            assert_eq!(profile.imap_port, Some(993));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn set_inbox_tracking_toggles_the_profile_flag() {
        setup();
        let state = ok(set_inbox_tracking, vec![json!(HEAD), json!(true)]);
        assert_eq!(state["tracking_enabled"], true);
        with_database(|db| {
            assert!(
                db.get_profile(HEAD)
                    .unwrap()
                    .unwrap()
                    .email_tracking_enabled
            );
            Ok(())
        })
        .unwrap();
        let state = ok(set_inbox_tracking, vec![json!(HEAD), json!(false)]);
        assert_eq!(state["tracking_enabled"], false);
    }

    #[test]
    fn disconnect_inbox_oauth_clears_the_shared_grant_and_tracking() {
        setup();
        with_database(|db| {
            db.persist_google_oauth_for_inbox(
                "receipts@example.com",
                "access-1",
                "refresh-1",
                Some(HEAD),
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let state = ok(inbox_state, vec![json!(HEAD)]);
        assert_eq!(state["oauth_connected"], true);
        assert_eq!(state["tracking_enabled"], true);

        let state = ok(disconnect_inbox_oauth, vec![json!(HEAD)]);
        assert_eq!(state["oauth_connected"], false);
        assert_eq!(state["tracking_enabled"], false);
        with_database(|db| {
            assert!(
                db.inbox_oauth_tokens("receipts@example.com")
                    .unwrap()
                    .is_none()
            );
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            assert!(!profile.has_usable_oauth_refresh());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn disconnect_inbox_oauth_refuses_when_no_inbox_is_set() {
        setup();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "987-654-321", "name": "No Mail Corp", "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "040", "registered_address": "a", "zip_code": "1600",
                                "phone": "1", "email": ""}
            })],
        );
        let refused = call(disconnect_inbox_oauth, vec![json!("98765432100000")]);
        assert_eq!(
            refused.unwrap_err(),
            "No inbox email is set, so there is nothing to disconnect."
        );
    }

    #[test]
    fn persist_oauth_grant_marks_connected_and_stays_secret_free() {
        setup();
        let db = database_handle().unwrap();
        let state = to_json(
            &persist_oauth_grant(&db, HEAD, "receipts@example.com", "access-x", "refresh-x")
                .unwrap(),
        );
        assert_eq!(state["oauth_connected"], true);
        assert_eq!(state["auth_method"], "GoogleOAuth");
        assert_eq!(state["tracking_enabled"], true);
        assert_eq!(state["oauth_inbox_email"], "receipts@example.com");
        let raw = serde_json::to_string(&state).unwrap();
        assert!(!raw.contains("access-x") && !raw.contains("refresh-x"));

        // An empty refresh fails closed — the inbox must not look connected.
        let refused = persist_oauth_grant(&db, HEAD, "receipts@example.com", "access-y", "  ");
        assert!(refused.unwrap_err().message().contains("refresh token"));
    }

    #[test]
    fn apply_connection_result_enables_tracking_and_a_network_failure_changes_nothing() {
        setup();
        let db = database_handle().unwrap();
        let success = to_json(&apply_connection_result(&db, HEAD, Ok(None), None, None).unwrap());
        assert_eq!(success["ok"], true);
        assert_eq!(success["state"]["tracking_enabled"], true);

        let failure = to_json(
            &apply_connection_result(
                &db,
                HEAD,
                Err(anyhow::anyhow!("connection reset by peer")),
                None,
                None,
            )
            .unwrap(),
        );
        assert_eq!(failure["ok"], false);
        assert_eq!(
            failure["message"].as_str().unwrap(),
            "Connection failed: could not reach the mail server, try again"
        );
        assert!(
            !failure["message"]
                .as_str()
                .unwrap()
                .contains("IMAP login refused")
        );
        assert_eq!(failure["state"]["tracking_enabled"], true);
    }

    #[test]
    fn a_tagged_probe_failure_is_the_one_person_facing_name() {
        setup();
        let db = database_handle().unwrap();
        for (kind, name) in [
            (
                bir_core::email::MailProbeFailureKind::ServerNotReached,
                "could not reach the mail server, try again",
            ),
            (
                bir_core::email::MailProbeFailureKind::SecureConnectionFailed,
                "secure connection failed",
            ),
            (
                bir_core::email::MailProbeFailureKind::LoginRefused,
                "login refused",
            ),
            (
                bir_core::email::MailProbeFailureKind::NotMailServer,
                "not a mail server",
            ),
        ] {
            with_database(|db| {
                let mut profile = db.get_profile(HEAD).unwrap().unwrap();
                profile.email_tracking_enabled = true;
                db.save_profile(profile).unwrap();
                Ok(())
            })
            .unwrap();
            let error = anyhow::Error::new(bir_core::email::MailProbeError::new(
                kind,
                "local mock detail",
            ));
            let failure =
                to_json(&apply_connection_result(&db, HEAD, Err(error), None, None).unwrap());
            let expected = if kind == bir_core::email::MailProbeFailureKind::LoginRefused {
                format!("Connection failed: {name}. Type the app password.")
            } else {
                format!("Connection failed: {name}")
            };
            assert_eq!(failure["message"].as_str().unwrap(), expected);
            let expected_tracking = kind != bir_core::email::MailProbeFailureKind::LoginRefused;
            assert_eq!(
                failure["state"]["tracking_enabled"], expected_tracking,
                "only a server refusal may turn tracking off"
            );
        }
    }

    #[test]
    fn a_capped_feed_walk_is_not_a_pending_return_on_check_now() {
        setup();
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::Partial {
                    pages: 50,
                    items: 0,
                    skipped: 0,
                    matches: bir_core::confirmations::ConfirmationMatchReport::default(),
                }
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| (true, false, None)));
        });
        let db = database_handle().unwrap();
        {
            let guard = db.lock().expect("database");
            let mut state = bir_core::db::AccountConfirmationFeedState::new(
                "https://account.example",
                "user-1",
            );
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-50".into());
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save feed state");
        }
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["still_pending"], false);
        assert_eq!(result["ok"], false);
        assert_eq!(result["feed"]["state"], "partial");
        let guard = db.lock().expect("database");
        assert!(
            guard
                .list_jobs()
                .unwrap_or_default()
                .iter()
                .any(|job| job.command.as_deref()
                    == Some(bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
                    && job.status == "Queued"),
            "the unfinished walk still continues on the feed job"
        );
    }

    #[test]
    fn a_client_sessions_check_now_returns_only_its_own_inbox_state() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcd efgh ijkl mnop"}),
            ],
        );
        with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, ROOT).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::RateLimited {
                    retry_after_unix: Some(123),
                }
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| (true, false, None)));
        });
        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], false);
        assert_eq!(result["still_pending"], false);
        assert_eq!(
            result["error"].as_str().unwrap(),
            "Could not check now; try again later."
        );
        assert!(
            result.get("feed").is_none(),
            "a client session gets no account-wide feed state or counts: {result}"
        );
        for key in [
            "feed_pending",
            "feed_last_check_at",
            "feed_last_check_status",
            "feed_last_check_log",
        ] {
            assert!(
                result["state"].get(key).is_none(),
                "Check Now leaks {key} to a client session: {result}"
            );
        }
        assert_eq!(result["state"]["inbox_email"], "receipts@example.com");

        let state = ok(inbox_state, vec![json!(HEAD)]);
        for key in [
            "feed_pending",
            "feed_last_check_at",
            "feed_last_check_status",
            "feed_last_check_log",
        ] {
            assert!(
                state.get(key).is_none(),
                "inbox_state leaks {key} to a client session: {state}"
            );
        }
    }

    #[test]
    fn a_client_inbox_check_is_scoped_to_the_signed_in_tin_on_a_shared_inbox() {
        setup();
        let shared = "filer@example.com";
        let juan_head = "00012345300000";
        with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().expect("profile");
            profile.email = shared.into();
            profile.imap_email = Some(shared.into());
            profile.email_tracking_enabled = true;
            db.save_profile(profile).unwrap();
            Ok(())
        })
        .unwrap();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "000-123-453", "name": "Juan Santos", "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "040", "registered_address": "1 Juan Street", "zip_code": "1600", "phone": "0280000000", "email": shared}
            })],
        );
        stage_submitted_return_for(juan_head, 1, shared.into());
        with_database(|db| {
            db.record_receipt_mail_skip(10, 1, shared, "too_large", Some(3_000_000))
                .unwrap();
            Ok(())
        })
        .unwrap();

        let owner_state = ok(inbox_state, vec![json!(HEAD)]);
        let owner_tins = owner_state["matching_tins"].as_array().unwrap();
        assert!(owner_tins.contains(&json!(HEAD)));
        assert!(owner_tins.contains(&json!(juan_head)));
        assert_eq!(owner_state["still_pending"], true);
        assert_eq!(owner_state["skipped_too_large"], 1);

        with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, ROOT).unwrap();
            Ok(())
        })
        .unwrap();
        let client_state = ok(inbox_state, vec![json!(HEAD)]);
        assert_eq!(client_state["matching_tins"], json!([HEAD]));
        assert_eq!(client_state["still_pending"], false);
        assert_eq!(client_state["past_window"], false);
        assert!(client_state.get("skipped_too_large").is_none());
        assert!(client_state.get("skipped_size_unknown").is_none());
        assert!(
            !serde_json::to_string(&client_state)
                .unwrap()
                .contains(juan_head),
            "Jane must never see Juan's TIN: {client_state}"
        );

        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::SignedOut
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| (true, true, None)));
        });
        let db = database_handle().unwrap();
        let first = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(first["ok"], true);
        assert_eq!(first["looked"], false);
        assert_eq!(first["still_pending"], false);
        assert_eq!(first["state"]["matching_tins"], json!([HEAD]));
        assert!(first["state"].get("skipped_too_large").is_none());

        stage_submitted_return_for(HEAD, 4, shared.into());
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::SignedOut
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| (true, true, None)));
        });
        let second = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(second["looked"], true);
        assert_eq!(second["still_pending"], true);
        assert_eq!(second["state"]["matching_tins"], json!([HEAD]));
        assert!(
            !serde_json::to_string(&second).unwrap().contains(juan_head),
            "the check response never carries Juan's TIN or waiting state: {second}"
        );
    }

    #[test]
    fn a_client_feed_only_check_stamps_the_feed_job_without_an_inbox_email() {
        setup();
        stage_feed_path_return();
        with_database(|db| {
            let mut profile = db.get_profile(HEAD).unwrap().expect("profile");
            profile.email.clear();
            profile.imap_email = None;
            db.save_profile(profile).unwrap();
            crate::client_session::record_taxpayer_sign_in(db, ROOT).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::RateLimited {
                    retry_after_unix: Some(123),
                }
            }));
        });
        let db = database_handle().unwrap();
        {
            let guard = db.lock().expect("database");
            let mut state = bir_core::db::AccountConfirmationFeedState::new(
                "https://account.example",
                "user-1",
            );
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-1".into());
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save feed state");
        }

        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], false);
        assert_eq!(result["looked"], false);
        assert_eq!(
            result["error"].as_str().unwrap(),
            "Could not check now; try again later."
        );
        let guard = db.lock().expect("database");
        let job = guard
            .list_jobs()
            .unwrap_or_default()
            .into_iter()
            .find(|job| {
                job.command.as_deref()
                    == Some(bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
            })
            .expect("feed job");
        assert!(job.last_run_at.is_some(), "the feed job is stamped");
        assert_eq!(
            job.output_log.as_deref(),
            Some("The account confirmation feed is rate-limited; it will retry.")
        );
    }

    #[test]
    fn a_client_check_now_stays_mailbox_only_with_a_feed_path_return_pending() {
        setup();
        stage_submitted_return(1, "receipts@example.com".into());
        stage_feed_path_return();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcd efgh ijkl mnop"}),
            ],
        );
        with_database(|db| {
            crate::client_session::record_taxpayer_sign_in(db, ROOT).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::Synced {
                    pages: 1,
                    items: 0,
                    skipped: 0,
                    matches: bir_core::confirmations::ConfirmationMatchReport::default(),
                }
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move |_email, db| {
                let guard = db.lock().expect("database");
                let mut draft = guard.get_2551q_draft(HEAD, 2026, 1).unwrap().unwrap();
                draft.transition_to_confirmed(chrono::Utc::now().to_rfc3339(), None, None);
                guard.save_confirmed_2551q_draft(&draft).unwrap();
                (true, false, None)
            }));
        });

        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], true);
        assert_eq!(result["looked"], true);
        assert_eq!(
            result["still_pending"], false,
            "a client response is mailbox-only even while its Buwiz-tracked return remains pending"
        );
        assert!(result.get("feed").is_none());
        assert!(result["state"].get("feed_pending").is_none());
    }

    #[test]
    fn a_rate_limited_feed_check_is_not_a_successful_check_now() {
        setup();
        TEST_FEED_CHECK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                bir_core::confirmation_sync::AccountConfirmationSyncOutcome::RateLimited {
                    retry_after_unix: Some(123),
                }
            }));
        });
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| (true, false, None)));
        });
        let db = database_handle().unwrap();
        {
            let guard = db.lock().expect("database");
            let mut state = bir_core::db::AccountConfirmationFeedState::new(
                "https://account.example",
                "user-1",
            );
            state.walk_in_progress = true;
            state.walk_cursor = Some("cursor-1".into());
            guard
                .save_account_confirmation_feed_state(&state)
                .expect("save feed state");
        }
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], false);
        assert_eq!(result["feed"]["state"], "rate_limited");
        assert_eq!(
            result["error"].as_str().unwrap(),
            "The account confirmation feed is rate-limited; it will retry."
        );
        let guard = db.lock().expect("database");
        let job = guard
            .list_jobs()
            .unwrap_or_default()
            .into_iter()
            .find(|job| {
                job.command.as_deref()
                    == Some(bir_core::background_cron::ACCOUNT_CONFIRMATION_POLL_COMMAND)
            })
            .expect("feed job");
        assert_eq!(
            job.status, "Queued",
            "the rate-limited feed check keeps its retry"
        );
        assert_eq!(
            job.output_log.as_deref(),
            Some("The account confirmation feed is rate-limited; it will retry.")
        );
    }

    #[test]
    fn missing_mailbox_verification_never_archives_the_check_job() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcd efgh ijkl mnop"}),
            ],
        );
        with_database(|db| {
            db.save_job(poll_job("receipts@example.com")).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| {
                (
                    false,
                    true,
                    Some("Verify your mailbox again to continue receipt tracking.".to_string()),
                )
            }));
        });
        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["still_pending"], true);
        with_database(|db| {
            let job = db
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.command.as_deref() == Some("bir_poll_email receipts@example.com"))
                .unwrap();
            assert_eq!(job.status, "Queued");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn check_inbox_now_runs_the_poll_and_stamps_the_job() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcd efgh ijkl mnop"}),
            ],
        );
        with_database(|db| {
            db.save_job(poll_job("receipts@example.com")).unwrap();
            Ok(())
        })
        .unwrap();

        // Fake transport: the real one is bir_core's IMAP fetch, covered by
        // bir-core tests; here the poll answers "worked, nothing pending".
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|email, _db| {
                assert_eq!(email, "receipts@example.com");
                (true, false, None)
            }));
        });
        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], true);
        assert_eq!(result["still_pending"], false);
        assert_eq!(result["error"], Value::Null);
        assert_eq!(result["state"]["inbox_email"], "receipts@example.com");
        with_database(|db| {
            let job = db
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.command.as_deref() == Some("bir_poll_email receipts@example.com"))
                .unwrap();
            // A clean poll with nothing left pending archives the job.
            assert_eq!(job.status, "Archived");
            assert!(job.last_run_at.is_some());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn check_inbox_now_reports_poll_failure_and_requeues_the_job() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcdefghijklmnop"}),
            ],
        );
        with_database(|db| {
            db.save_job(poll_job("receipts@example.com")).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| {
                (false, true, Some("IMAP authentication failed".to_string()))
            }));
        });
        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], false);
        assert_eq!(result["still_pending"], true);
        assert_eq!(result["error"], "IMAP authentication failed");
        with_database(|db| {
            let job = db
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.command.as_deref() == Some("bir_poll_email receipts@example.com"))
                .unwrap();
            assert_eq!(job.status, "Queued");
            assert_eq!(job.retries, 1);
            assert_eq!(
                job.output_log.as_deref(),
                Some("IMAP authentication failed")
            );
            Ok(())
        })
        .unwrap();
    }

    /// #504 review: a check whose error leaves nothing pending (a Google grant this build cannot renew) ends the job,
    /// as the scheduler does, instead of queueing another try.
    #[test]
    fn check_inbox_now_archives_the_job_when_nothing_is_left_pending() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "app_password": "abcdefghijklmnop"}),
            ],
        );
        with_database(|db| {
            db.save_job(poll_job("receipts@example.com")).unwrap();
            Ok(())
        })
        .unwrap();
        TEST_INBOX_POLL.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_email, _db| {
                (
                    false,
                    false,
                    Some(bir_core::email::GOOGLE_NOT_IN_THIS_VERSION.to_string()),
                )
            }));
        });
        let db = database_handle().unwrap();
        let result = to_json(&check_inbox_now_run(HEAD, &db).unwrap());
        assert_eq!(result["ok"], false);
        assert_eq!(result["still_pending"], false);
        with_database(|db| {
            let job = db
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.command.as_deref() == Some("bir_poll_email receipts@example.com"))
                .unwrap();
            assert_eq!(job.status, "Archived");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn check_inbox_now_refuses_without_an_inbox_address() {
        setup();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "987-654-321", "name": "No Mail Corp", "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "040", "registered_address": "a", "zip_code": "1600",
                                "phone": "1", "email": ""}
            })],
        );
        let db = database_handle().unwrap();
        let refused = check_inbox_now_run("98765432100000", &db);
        assert!(
            refused
                .unwrap_err()
                .message()
                .contains("No inbox email is set")
        );
    }

    // ---------- no test reaches the network through an inbox verb ----------

    /// Calls the registered async verb `name` for `tin` the way the page
    /// does: its network leg runs on the verb's own thread, which a fake
    /// installed on the test thread never reaches.
    fn call_async_verb(name: &str, tin: &str) -> Result<Value, String> {
        let future = crate::bir_module::module()
            .begin(name, &args(vec![json!(tin)]))
            .map_err(|error| error.message().to_string())?;
        futures::executor::block_on(future)
            .map(|value| to_json(&value))
            .map_err(|error| error.message().to_string())
    }

    /// The poll leg refuses without a fake on its thread, through the
    /// registered verb (its `inbox-check` thread) and on this one, and the
    /// job row stays as saved: no poll ran.
    #[test]
    fn check_inbox_now_refuses_to_poll_without_a_fake() {
        setup();
        with_database(|db| {
            db.save_job(poll_job("office@example.com")).unwrap();
            Ok(())
        })
        .unwrap();
        let refused = "The inbox poll is not available in tests.";
        assert_eq!(
            call_async_verb("check_inbox_now", HEAD).unwrap_err(),
            refused
        );
        let db = database_handle().unwrap();
        assert_eq!(
            check_inbox_now_run(HEAD, &db).unwrap_err().message(),
            refused
        );
        with_database(|db| {
            let job = db
                .list_jobs()
                .unwrap()
                .into_iter()
                .find(|job| job.command.as_deref() == Some("bir_poll_email office@example.com"))
                .unwrap();
            assert_eq!(job.status, "Queued");
            assert_eq!(job.retries, 0);
            assert_eq!(job.last_run_at, None);
            Ok(())
        })
        .unwrap();
    }

    /// The login probe refuses without a fake on its thread, through the
    /// registered verb and on this one, before any verdict is recorded (a
    /// failed probe would turn tracking off). A fake installed on this thread
    /// answers in its place.
    #[test]
    fn test_inbox_connection_refuses_to_log_in_without_a_fake() {
        setup();
        ok(set_inbox_tracking, vec![json!(HEAD), json!(true)]);
        let refused = "The inbox connection test is not available in tests.";
        assert_eq!(
            call_async_verb("test_inbox_connection", HEAD).unwrap_err(),
            refused
        );
        let db = database_handle().unwrap();
        assert_eq!(
            test_inbox_connection_run(HEAD, &db, None)
                .unwrap_err()
                .message(),
            refused
        );
        assert_eq!(ok(inbox_state, vec![json!(HEAD)])["tracking_enabled"], true);

        TEST_INBOX_CONNECTION.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|profile| {
                assert_eq!(profile.inbox_email(), "office@example.com");
                Err(anyhow::Error::new(bir_core::email::MailProbeError::new(
                    bir_core::email::MailProbeFailureKind::LoginRefused,
                    "IMAP login refused",
                )))
            }));
        });
        let verdict = to_json(&test_inbox_connection_run(HEAD, &db, None).unwrap());
        assert_eq!(verdict["ok"], false);
        assert_eq!(verdict["state"]["tracking_enabled"], false);
    }

    /// #611: a successful Verify marks the exact app-password credential it logged in with.
    #[test]
    fn verify_marks_the_exact_app_password_it_tested() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.example.test", "imap_port": 993, "app_password": "fixture-password"}),
            ],
        );
        TEST_INBOX_CONNECTION.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|profile| {
                assert_eq!(profile.imap_host.as_deref(), Some("imap.example.test"));
                Ok(None)
            }));
        });
        with_database(|db| {
            db.record_alert(
                Some(HEAD),
                "mailbox_verification_migration_required",
                bir_core::db::AlertSeverity::Warning,
                "Verify your mailbox again",
                "fixture migration notice",
                bir_core::db::AlertAction::OpenProfileManager,
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let db = database_handle().unwrap();
        let verdict = to_json(&test_inbox_connection_run(HEAD, &db, None).unwrap());
        assert_eq!(verdict["ok"], true);
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            assert!(profile.has_verified_imap_app_password());
            assert!(profile.imap_app_password_verified_at.is_some());
            assert!(
                !db.list_active_alerts(Some(HEAD))
                    .unwrap()
                    .iter()
                    .any(|alert| alert.kind == "mailbox_verification_migration_required")
            );
            Ok(())
        })
        .unwrap();
    }

    /// #611: if Save changes the password while Verify is running, the successful probe of the old
    /// password must not make the untested replacement count as verified.
    #[test]
    fn a_save_during_verify_does_not_make_the_untested_password_verified() {
        setup();
        ok(
            set_inbox_app_password,
            vec![
                json!(HEAD),
                json!({"imap_email": "receipts@example.com", "imap_host": "imap.example.test", "imap_port": 993, "app_password": "fixture-password"}),
            ],
        );
        TEST_INBOX_CONNECTION.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|_profile| {
                with_database(|db| {
                    let mut current = db.get_profile(HEAD).unwrap().unwrap();
                    current.imap_app_password = Some("untested-fixture-password".to_string());
                    db.save_profile(current).unwrap();
                    Ok(())
                })
                .unwrap();
                Ok(None)
            }));
        });
        let db = database_handle().unwrap();
        let verdict = to_json(&test_inbox_connection_run(HEAD, &db, None).unwrap());
        assert_eq!(verdict["ok"], false);
        with_database(|db| {
            let profile = db.get_profile(HEAD).unwrap().unwrap();
            assert_eq!(
                profile.imap_app_password.as_deref(),
                Some("untested-fixture-password")
            );
            assert!(!profile.has_verified_imap_app_password());
            assert_eq!(profile.imap_app_password_verified_key, None);
            Ok(())
        })
        .unwrap();
    }

    /// The browser sign-in refuses without a fake on its thread, through the
    /// registered verb and on this one, and nothing is connected. A fake
    /// installed on this thread answers in its place.
    #[test]
    fn connect_inbox_oauth_refuses_to_open_a_browser_without_a_fake() {
        setup();
        let refused = "The Google sign-in is not available in tests.";
        assert_eq!(
            call_async_verb("connect_inbox_oauth", HEAD).unwrap_err(),
            refused
        );
        let db = database_handle().unwrap();
        assert_eq!(
            connect_inbox_oauth_run(HEAD, &db, None)
                .unwrap_err()
                .message(),
            refused
        );
        assert_eq!(ok(inbox_state, vec![json!(HEAD)])["oauth_connected"], false);

        TEST_INBOX_OAUTH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                Ok((
                    "receipts@example.com".to_string(),
                    "access-z".to_string(),
                    "refresh-z".to_string(),
                ))
            }));
        });
        let state = to_json(&connect_inbox_oauth_run(HEAD, &db, None).unwrap());
        assert_eq!(state["oauth_connected"], true);
        assert_eq!(state["oauth_inbox_email"], "receipts@example.com");
    }

    /// The browser-open failure keeps its own plain sentence through the host error surface, rather than becoming a
    /// generic OAuth failure. Other OAuth failures keep the legacy prefix.
    #[test]
    fn connect_inbox_oauth_browser_failure_stays_plain_and_other_failures_keep_the_prefix() {
        setup();
        let db = database_handle().unwrap();
        TEST_INBOX_OAUTH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                Err(anyhow::Error::new(bir_core::email::BrowserNotOpened))
            }));
        });
        assert_eq!(
            connect_inbox_oauth_run(HEAD, &db, None)
                .unwrap_err()
                .message(),
            bir_core::email::BROWSER_NOT_OPENED_MESSAGE
        );

        TEST_INBOX_OAUTH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| Err(anyhow::anyhow!("callback refused"))));
        });
        assert_eq!(
            connect_inbox_oauth_run(HEAD, &db, None)
                .unwrap_err()
                .message(),
            "OAuth failed: callback refused"
        );
    }

    // ---------- year facts (interface I-1) ----------

    const JUANA_ROOT: &str = "000123453";
    const JUANA_HEAD: &str = "00012345300000";

    /// Fresh database with the demo individual and her head office.
    fn setup_individual() {
        use_ephemeral_database();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "000-123-453",
                "name": "Juana Santos",
                "taxpayer_type": "Individual",
                "head_office": {
                    "rdo_code": "039",
                    "registered_address": "Quezon City",
                    "zip_code": "1100",
                    "phone": "09170000000",
                    "email": "juana@example.com"
                }
            })],
        );
    }

    fn bir_call(name: &str, values: Vec<Value>) -> Result<Value, String> {
        crate::bir_module::module()
            .call(name, &args(values))
            .map(|value| to_json(&value))
            .map_err(|error| error.message().to_string())
    }

    /// A saved Draft 2551Q for Q1 of `year`, built from the year's profile,
    /// with Item 13 answered.
    fn save_year_return(
        tin: &str,
        year: u16,
        eight_percent: bool,
    ) -> bir_core::forms::Form2551QDraft {
        use bir_core::forms::form_2551q::Item13Election;
        with_database(|db| {
            let profile = db.get_profile_for_year(tin, year).unwrap().unwrap();
            let mut draft =
                bir_core::forms::Form2551QDraft::new_from_effective_profile(&profile, year, 1);
            draft.item_13_election = if eight_percent {
                Item13Election::EightPercent
            } else {
                Item13Election::Graduated
            };
            db.save_2551q_draft(&draft).unwrap();
            Ok(draft)
        })
        .unwrap()
    }

    /// Queue a saved 2551Q whose email is a nine-digit Buwiz address, with
    /// the screen's email edit provenance present or absent as `edited` says,
    /// and return the email the queued row carries.
    fn queued_2551q_email(edited: bool) -> String {
        setup_individual();
        ok(
            set_year_facts,
            vec![
                json!(JUANA_HEAD),
                json!(2025),
                json!({"tax_classification": "SelfEmployed"}),
            ],
        );
        let mut draft = save_year_return(JUANA_HEAD, 2025, true);
        draft.email = "987654321@buwiz.com".into();
        if edited {
            draft.profile_edits = vec!["txtEmail#occurrence-1".into()];
        }
        with_database(|db| {
            db.save_2551q_draft(&draft)
                .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();
        bir_call(
            "queue_form_draft",
            vec![json!(JUANA_HEAD), json!("2551Q"), json!(2025), json!(1)],
        )
        .unwrap_or_else(|error| panic!("2551Q queues: {error}"));
        with_database(|db| {
            db.get_2551q_draft(JUANA_HEAD, 2025, 1)
                .map_err(|error| HostError::new(error.to_string()))?
                .map(|draft| draft.email)
                .ok_or_else(|| HostError::new("queued 2551Q missing"))
        })
        .unwrap()
    }

    /// A different TIN root's Buwiz address typed into the return's email box
    /// is the filer's value: Queue does not silently replace it.
    #[test]
    fn queueing_a_2551q_keeps_an_edited_other_root_buwiz_address() {
        assert_eq!(queued_2551q_email(true), "987654321@buwiz.com");
    }

    /// The same address without the return's edit provenance is a stale
    /// profile-derived value and still re-resolves to the person's own email.
    #[test]
    fn queueing_a_2551q_replaces_an_unedited_stale_buwiz_address() {
        assert_eq!(queued_2551q_email(false), "juana@example.com");
    }

    #[test]
    fn year_facts_round_trip_through_the_host() {
        setup_individual();
        ok(
            create_branch,
            vec![
                json!(JUANA_ROOT),
                json!({"branch_code": "00001", "name": "Stall"}),
            ],
        );
        let branch = "00012345300001";
        ok(
            set_yearly_forms,
            vec![json!(branch), json!(2025), json!(["2551Q", "1701"])],
        );
        let view = ok(
            set_year_facts,
            vec![
                json!(branch),
                json!(2025),
                json!({"tax_classification": "SelfEmployed", "line_of_business": "Stall"}),
            ],
        );
        assert_eq!(view["tin"], branch);
        assert_eq!(view["year"], 2025);
        assert_eq!(view["facts"]["tax_classification"], "SelfEmployed");
        assert_eq!(view["facts"]["line_of_business"], "Stall");
        assert_eq!(view["facts"]["income_tax_election"], Value::Null);
        assert_eq!(view["facts"]["atc_codes"], json!([]));
        assert_eq!(view["owner"]["tax_classification"], "head_office");
        assert_eq!(view["owner"]["line_of_business"], "branch");
        assert_eq!(view["used_by"]["birth_date"], json!(["1701"]));
        assert_eq!(
            view["used_by"]["income_tax_election"],
            json!(["1701", "2551Q"])
        );
        assert!(
            view["not_set"]
                .as_array()
                .unwrap()
                .contains(&json!("birth_date"))
        );
        assert_eq!(view["election_locked"], false);
        assert_eq!(view["election_source"], Value::Null);
        // The head office holds the income type, not the line of business.
        let head = ok(year_facts, vec![json!(JUANA_HEAD), json!(2025)]);
        assert_eq!(head["facts"]["tax_classification"], "SelfEmployed");
        assert_eq!(head["facts"]["line_of_business"], Value::Null);
        assert_eq!(head["used_by"]["tax_classification"], json!([]));
        // Null clears; an unknown key or value is refused.
        let cleared = ok(
            set_year_facts,
            vec![
                json!(branch),
                json!(2025),
                json!({"line_of_business": null}),
            ],
        );
        assert_eq!(cleared["facts"]["line_of_business"], Value::Null);
        assert!(
            call(
                set_year_facts,
                vec![
                    json!(branch),
                    json!(2025),
                    json!({"is_vat_registered": true})
                ]
            )
            .is_err()
        );
        assert!(
            call(
                set_year_facts,
                vec![json!(branch), json!(2025), json!({"eopt_tier": "Huge"})]
            )
            .is_err()
        );

        let chips = ok(tax_types_for_year, vec![json!(branch), json!(2025)]);
        assert_eq!(
            chips,
            json!([
                {"type": "percentage_tax", "label": "Percentage tax", "forms": ["2551Q"]},
                {"type": "income_tax", "label": "Income tax", "forms": ["1701"]},
            ])
        );
        assert_eq!(
            ok(tax_types_for_year, vec![json!(branch), json!(2024)]),
            json!([])
        );

        // Two annual income tax returns of one kind are named, for a warning.
        assert_eq!(
            ok(
                annual_return_conflicts,
                vec![json!(["1701", "1701A", "2551Q", "1702RT"])]
            ),
            json!([["1701", "1701A"]])
        );
        assert_eq!(
            ok(annual_return_conflicts, vec![json!(["1701", "1701Q"])]),
            json!([])
        );
    }

    #[test]
    fn update_taxpayer_accepts_a_birth_date() {
        setup_individual();
        let set = ok(
            update_taxpayer,
            vec![json!(JUANA_ROOT), json!({"birth_date": "1990-01-02"})],
        );
        assert_eq!(set["birth_date"], "1990-01-02");
        let kept = ok(
            update_taxpayer,
            vec![json!(JUANA_ROOT), json!({"name": "Juana D. Santos"})],
        );
        assert_eq!(kept["birth_date"], "1990-01-02", "omitted: unchanged");
        let cleared = ok(
            update_taxpayer,
            vec![json!(JUANA_ROOT), json!({"birth_date": null})],
        );
        assert_eq!(cleared["birth_date"], Value::Null);
        assert!(
            call(
                update_taxpayer,
                vec![json!(JUANA_ROOT), json!({"birth_date": "Jan 2"})]
            )
            .is_err()
        );
    }

    /// The current screens' calls keep working on year facts: readiness,
    /// the registration control and the 2551Q Item 13 question.
    #[test]
    fn the_election_host_functions_map_onto_year_facts() {
        setup_individual();
        let ready = ok(
            income_tax_election_readiness,
            vec![json!(JUANA_HEAD), json!(2025)],
        );
        assert_eq!(ready["gap"], "not_business_income");
        assert_eq!(ready["new_registration_after"], Value::Null);
        assert_eq!(ready["issues"], json!([]));
        assert!(
            call(
                record_income_tax_election,
                vec![json!(JUANA_HEAD), json!(2025), json!("eight_percent")]
            )
            .is_err()
        );
        assert_eq!(
            ok(
                confirm_income_registration,
                vec![
                    json!(JUANA_HEAD),
                    json!("SelfEmployed"),
                    json!("2025-01-01")
                ]
            ),
            json!(true)
        );
        let ready = ok(
            income_tax_election_readiness,
            vec![json!(JUANA_HEAD), json!(2025)],
        );
        assert_eq!(ready["gap"], "ready");
        assert_eq!(ready["classification"], "SelfEmployed");
        assert_eq!(
            ok(
                record_income_tax_election,
                vec![json!(JUANA_HEAD), json!(2025), json!("eight_percent")]
            ),
            json!(true)
        );
        let view = ok(year_facts, vec![json!(JUANA_HEAD), json!(2025)]);
        assert_eq!(view["facts"]["income_tax_election"], "EightPercent");
        assert_eq!(view["election_source"], "Tax profile");
        // No confirmed profile version was written for any of it.
        with_database(|db| {
            assert!(
                db.get_profile(JUANA_HEAD)
                    .unwrap()
                    .unwrap()
                    .profile_versions
                    .is_empty()
            );
            Ok(())
        })
        .unwrap();
    }

    /// The 2551Q call sites in the host — the queue (`queue_form_draft`),
    /// the page's "Use profile values" (`screen_form_use_profile`) and its
    /// open (`screen_form_open`) — for a profile with no confirmed version
    /// and for one whose versions are only drafts and reviews.
    #[test]
    fn the_2551q_host_paths_need_no_confirmed_profile_version() {
        use bir_core::profile::{TaxProfileVersion, TaxProfileVersionStatus};
        for messy in [false, true] {
            setup_individual();
            ok(
                set_year_facts,
                vec![
                    json!(JUANA_HEAD),
                    json!(2025),
                    json!({"tax_classification": "SelfEmployed"}),
                ],
            );
            if messy {
                with_database(|db| {
                    let mut profile = db.get_profile(JUANA_HEAD).unwrap().unwrap();
                    let mut draft = TaxProfileVersion::from_profile_backfill(&profile);
                    draft.id = "draft".into();
                    draft.status = TaxProfileVersionStatus::Draft;
                    draft.cor.registered_name = "Someone Else".into();
                    let mut review = draft.clone();
                    review.id = "review".into();
                    review.status = TaxProfileVersionStatus::NeedsReview;
                    review.effective_from = None;
                    profile.profile_versions = vec![draft, review];
                    db.save_profile(profile).unwrap();
                    Ok(())
                })
                .unwrap();
            }

            // The page opens a 2551Q of the year from the year's facts.
            let opened = block_on_open(JUANA_HEAD, 2025, 2);
            assert_eq!(
                opened["draft"]["taxpayer_name"], "Juana Santos",
                "messy={messy}"
            );
            assert!(
                opened["draft"]["profile_resolution_error"].is_null(),
                "messy={messy}"
            );

            // "Use profile values" on a Q2 draft takes the recorded election.
            let draft = save_year_return(JUANA_HEAD, 2025, true);
            with_database(|db| {
                db.record_income_tax_election(
                    JUANA_HEAD,
                    2025,
                    bir_core::profile::IncomeTaxElection::EightPercent,
                )
                .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            let mut q2 = serde_json::to_value(&draft).unwrap();
            q2["quarter"] = json!(2);
            q2["id"] = Value::Null;
            q2["annual_income_tax_election"] = json!("unrecorded");
            let used = bir_call(
                "screen_form_use_profile",
                vec![json!("2551Q"), json!(2025), json!(2), q2],
            )
            .unwrap_or_else(|error| panic!("messy={messy}: {error}"));
            assert_eq!(used["draft"]["annual_income_tax_election"], "eight_percent");
            assert!(used["draft"]["profile_resolution_error"].is_null());

            // The queue.
            let id = bir_call(
                "queue_form_draft",
                vec![json!(JUANA_HEAD), json!("2551Q"), json!(2025), json!(1)],
            )
            .unwrap_or_else(|error| panic!("messy={messy}: {error}"));
            assert!(id.as_f64().unwrap() > 0.0);
            let view = ok(year_facts, vec![json!(JUANA_HEAD), json!(2025)]);
            assert_eq!(view["facts"]["income_tax_election"], "EightPercent");
        }
    }

    fn block_on_open(tin: &str, year: u16, quarter: u8) -> Value {
        let future = crate::bir_module::module()
            .begin(
                "screen_form_open",
                &args(vec![
                    json!(tin),
                    json!("2551Q"),
                    json!(year),
                    json!(quarter),
                ]),
            )
            .unwrap();
        let mut future = std::pin::pin!(future);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
                return to_json(&output.unwrap());
            }
        }
    }

    // ---------- the account's TINs (Track D) ----------

    /// A fixed access token, as the host's sign-in would give it.
    struct FixedToken(String);
    impl bir_core::bir_submit::TokenSource for FixedToken {
        fn access_token(
            &self,
            _force_refresh: bool,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<String, bir_core::bir_submit::ClientError>>
                    + Send
                    + '_,
            >,
        > {
            let token = self.0.clone();
            Box::pin(async move { Ok(token) })
        }
        fn login(&self) -> Option<String> {
            Some("filer@example.test".into())
        }
        fn session_ended(&self) {}
    }

    /// The in-repo mock account on a runtime of its own, its rows linking to
    /// the app's account site, and a client for it installed on this thread
    /// for the account verbs.
    fn against_the_account(body: impl FnOnce(&bir_core::mock_account::MockAccount)) {
        against_the_account_with(bir_core::mock_account::MockOptions::default(), body);
    }

    fn against_the_account_with(
        options: bir_core::mock_account::MockOptions,
        body: impl FnOnce(&bir_core::mock_account::MockAccount),
    ) {
        use bir_core::mock_account::MockAccount;
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mock = runtime
            .block_on(MockAccount::start_with(
                "127.0.0.1:0".parse().unwrap(),
                bir_core::mock_account::MockOptions {
                    account_origin: Some(bir_core::bir_submit::tins::account_site()),
                    ..options
                },
            ))
            .unwrap();
        let token = mock.app_token("filer@example.test");
        let submitter = Submitter::new(
            bir_core::bir_submit::SubmitConfig::new(&mock.url()).unwrap(),
            Box::new(bir_core::bir_submit::secrets::MemoryStore::default()),
            std::sync::Arc::new(FixedToken(token)),
        );
        TEST_ACCOUNT_SUBMITTER
            .with(|slot| *slot.borrow_mut() = Some(std::sync::Arc::new(submitter)));
        struct Uninstall;
        impl Drop for Uninstall {
            fn drop(&mut self) {
                TEST_ACCOUNT_SUBMITTER.with(|slot| slot.borrow_mut().take());
                IGNORE_SESSION_EPOCH_FOR_FIXED_TOKEN_TEST.with(|flag| flag.set(false));
            }
        }
        let _uninstall = Uninstall;
        IGNORE_SESSION_EPOCH_FOR_FIXED_TOKEN_TEST.with(|flag| flag.set(true));
        body(&mock);
    }

    /// Calls the registered async verb `name` with `values`, as the page does.
    fn call_verb(name: &str, values: Vec<Value>) -> Result<Value, String> {
        let future = crate::bir_module::module()
            .begin(name, &args(values))
            .map_err(|error| error.message().to_string())?;
        futures::executor::block_on(future)
            .map(|value| to_json(&value))
            .map_err(|error| error.message().to_string())
    }

    /// "Juana Santos", an individual, beside the corporation of [`setup`].
    fn add_juana() {
        ok(
            create_taxpayer,
            vec![
                json!({"tin_root": "000-123-453", "name": "Juana Santos", "taxpayer_type": "Individual", "head_office": {}}),
            ],
        );
    }

    /// AL2's real-entry regression test: the verb's own context reaches the process-wide
    /// AccountTokens. The client is the test client's only injection; its token source is the
    /// real one, not FixedToken.
    #[test]
    fn account_tins_through_real_account_tokens_uses_the_verb_context() {
        use bir_core::mock_account::{MockAccount, MockOptions, TinState};
        let _turn = crate::session::test_turn();
        setup();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mock = runtime
            .block_on(MockAccount::start_with(
                "127.0.0.1:0".parse().unwrap(),
                MockOptions::default(),
            ))
            .unwrap();
        let email = "filer@example.test";
        mock.add_tin(email, "123-456-788-00000", TinState::Approved);
        let access = mock.app_token(email);
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: mock.url(),
            access_token: access,
            refresh_token: "refresh-not-needed-while-access-is-valid".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-filer".into(),
            email: Some(email.into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        let owner = crate::session::Owner::of_stored(&stored).unwrap();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::session::begin_open(owner, 1, crate::session::OpenWhy::SignIn);
        let submitter = Submitter::new(
            bir_core::bir_submit::SubmitConfig::new(&mock.url()).unwrap(),
            Box::new(bir_core::bir_submit::secrets::MemoryStore::default()),
            std::sync::Arc::new(bir_core::account_session::AccountTokens),
        );
        TEST_ACCOUNT_SUBMITTER
            .with(|slot| *slot.borrow_mut() = Some(std::sync::Arc::new(submitter)));
        let result = call_verb("account_tins", vec![json!(0)]);
        let list = result
            .unwrap_or_else(|error| panic!("the real AccountTokens verb call failed: {error}"));
        assert_eq!(list["complete"], true);
        assert!(
            list["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| { row["tin_root"] == "123456788" && row["state"] == "activated" }),
            "the account row did not list: {list}"
        );

        // F5's positive control through the same real AccountTokens wiring: activate_tin posts
        // the snapshot room's profile and answers its row while the session is unchanged.
        add_branch("00001");
        let row = call_verb("activate_tin", vec![json!("12345678800001")])
            .unwrap_or_else(|error| panic!("the real AccountTokens activate call failed: {error}"));
        assert_eq!(row["tin_root"], ROOT);
        assert!(mock.tax_profile_posts() >= 1, "activate_tin never posted");

        // A session change after the client call drops the answer instead of applying it. The
        // write itself was still made under the verb snapshot's owner and epoch; nothing of the
        // newer session supplies either the profile data or the token.
        add_branch("00002");
        AFTER_ACCOUNT_WORK.lock().unwrap().insert(
            crate::session::snapshot().epoch,
            Box::new(|| {
                crate::session::reset_for_tests();
            }),
        );
        let answer = call_verb("activate_tin", vec![json!("12345678800002")]);
        TEST_ACCOUNT_SUBMITTER.with(|slot| slot.borrow_mut().take());
        crate::session::reset_for_tests();
        bir_core::account_session::clear_stored().unwrap();
        assert_eq!(
            answer,
            Err("The signed-in account changed; try again.".to_owned()),
            "an answer from before the session change was applied"
        );
    }

    /// One row per TIN and branch on the account, reduced to what screens
    /// show, then a `not_activated` row for each branch on this device the
    /// account lacks.
    #[test]
    fn account_tins_lists_the_account_and_marks_local_profiles_not_activated() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        add_branch("00001");
        add_juana();
        against_the_account(|mock| {
            let email = "filer@example.test";
            mock.add_tin(email, "123-456-788-00000", TinState::Approved);
            mock.add_tin(
                email,
                "000-123-453-00000",
                TinState::NeedsFix {
                    reasons: vec![("blurry".into(), "A photo is too blurry to read.".into())],
                    note: None,
                },
            );
            mock.add_tin(email, "000-123-460-00000", TinState::Pending);
            mock.add_tin(email, "111-111-114-00000", TinState::Approved);
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["complete"], true);
            assert_eq!(list["stale"], false);
            let fetched_at = list["fetched_at"].as_f64().unwrap();
            let rows = list["rows"].as_array().unwrap();
            let states: Vec<(&str, &str, &str)> = rows
                .iter()
                .map(|row| {
                    (
                        row["tin_root"].as_str().unwrap(),
                        row["branch"].as_str().unwrap(),
                        row["state"].as_str().unwrap(),
                    )
                })
                .collect();
            assert_eq!(
                states,
                [
                    ("000000000", "00000", "activated"),
                    ("123456788", "00000", "activated"),
                    ("111111114", "00000", "activated"),
                    ("000123453", "00000", "fix"),
                    ("000123460", "00000", "pending"),
                    ("123456788", "00001", "not_activated"),
                ]
            );
            for row in rows {
                assert_eq!(row["stale"], false);
                assert_eq!(row["fetched_at"].as_f64().unwrap(), fetched_at);
                assert_eq!(row["action_url"].is_null(), row["state"] != "fix", "{row}");
                assert_eq!(
                    row["test_only"],
                    row["tin_root"] == "111111114" || row["tin_root"] == "000000000",
                    "{row}"
                );
            }
            assert!(
                rows[3]["action_url"]
                    .as_str()
                    .unwrap()
                    .starts_with("https://account.buwiz.com/tins/claims/")
            );
            assert_eq!(
                rows[3]["message"],
                "Sent back for a fix: A photo is too blurry to read."
            );
            assert!(rows[5]["message"].is_null());
            assert_eq!(mock.tax_profile_posts(), 0, "a read never adds");

            // A fresh non-stale list creates the missing local profiles inside this
            // snapshot's room. They are absent from this answer's local rows (the
            // snapshot was read before the network call), and a second pull is
            // idempotent.
            assert_eq!(list["sync_changed"], true);
            with_database(|db| {
                for tin in ["00012346000000", "00000000000000", "11111111400000"] {
                    assert!(
                        db.get_profile(tin).unwrap().is_some(),
                        "the account row did not become a local profile: {tin}"
                    );
                }
                let juana = db.get_profile("00012345300000").unwrap().unwrap();
                assert_eq!(juana.full_name, "SYNTHETIC TAXPAYER");
                Ok(())
            })
            .unwrap();
            let second = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(second["sync_changed"], false);
        });
    }

    /// A fresh row that no longer carries `confirmation_email` clears the
    /// stored Buwiz address on this read: absent means cleared, never "keep
    /// the old one". The unit layer proves the write; this proves the verb's
    /// live path runs it on a fresh read.
    #[test]
    fn a_fresh_row_without_confirmation_email_clears_the_stored_address() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::{TinMail, TinState};
        setup();
        against_the_account(|mock| {
            mock.set_tin_mail(TinMail::On);
            mock.add_tin(
                "filer@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            let first = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(first["stale"], false);
            with_database(|db| {
                let stored: Option<String> = db
                    .conn_for_tests()
                    .query_row(
                        "SELECT json_extract(data_json, '$.confirmation_email') FROM profiles WHERE tin = '00022233300000'",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|error| HostError::new(error.to_string()))?;
                assert_eq!(stored.as_deref(), Some("000222333@buwiz.com"));
                Ok(())
            })
            .unwrap();

            mock.set_tin_mail(TinMail::Off);
            let second = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(second["stale"], false);
            assert_eq!(
                second["sync_changed"], true,
                "the email clear alone must mark the answer changed so screens reload"
            );
            with_database(|db| {
                let stored: Option<String> = db
                    .conn_for_tests()
                    .query_row(
                        "SELECT json_extract(data_json, '$.confirmation_email') FROM profiles WHERE tin = '00022233300000'",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|error| HostError::new(error.to_string()))?;
                assert_eq!(
                    stored, None,
                    "a fresh row without confirmation_email must clear the stored address"
                );
                Ok(())
            })
            .unwrap();
        });
    }

    /// A details merge that changes the room is a display change even when no
    /// profile was created, renamed or retyped: the chips must reload.
    #[test]
    fn a_details_merge_change_marks_account_tins_sync_changed() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            mock.seed_details("00022233300000", &[("zip_code", "1100")]);
            let first = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(
                first["sync_changed"], true,
                "the first sync creates the row"
            );
            let unchanged = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(
                unchanged["sync_changed"], false,
                "control: no details changed"
            );
            mock.seed_details("00022233300000", &[("zip_code", "1600")]);
            let changed = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(
                changed["sync_changed"], true,
                "the details merge alone must mark the answer changed"
            );
        });
    }

    /// The list memory answers a chip's cached read; only the server read that
    /// made the list applies account-profile sync. Otherwise every chip's read
    /// would rewrite server-owned facts over a local edit made since the pull.
    #[test]
    fn account_tins_answered_from_cache_does_not_sync_again() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            let first = call_verb("account_tins", vec![json!(60)]).unwrap();
            assert_eq!(first["sync_changed"], true);
            with_database(|db| {
                db.conn_for_tests()
                    .execute(
                        "UPDATE profiles SET data_json = json_set(data_json, '$.full_name', 'Typed Locally')
                         WHERE tin = '00022233300000'",
                        [],
                    )
                    .map_err(|error| HostError::new(error.to_string()))?;
                assert_eq!(
                    db.get_profile("00022233300000").unwrap().unwrap().full_name,
                    "Typed Locally"
                );
                Ok(())
            })
            .unwrap();

            let second = call_verb("account_tins", vec![json!(60)]).unwrap();
            assert_eq!(second["sync_changed"], false);
            with_database(|db| {
                assert_eq!(
                    db.get_profile("00022233300000").unwrap().unwrap().full_name,
                    "Typed Locally",
                    "a cached account answer must not write the room again"
                );
                Ok(())
            })
            .unwrap();
        });
    }

    /// A local sync failure does not turn the account read into a failure,
    /// but the answer carries it so a manual Refresh cannot call the pull a
    /// success.
    #[test]
    fn account_tins_reports_a_sync_failure_in_the_answer() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            with_database(|db| {
                db.conn_for_tests()
                    .execute(
                        "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                        rusqlite::params![
                            "00022233300001",
                            rusqlite::types::Value::Blob(vec![255]),
                        ],
                    )
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();

            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], false);
            assert_eq!(list["sync_error"], ACCOUNT_PROFILE_SYNC_ERROR);
            assert!(
                list["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["tin_root"] == "000222333"),
                "the account row itself still answers: {list}"
            );
        });
    }

    /// A cached account answer retries a failed sync instead of dropping its error. While the
    /// local failure remains the error is still answered; once the room can take the sync, the
    /// same cached answer applies it and clears the error.
    #[test]
    fn account_tins_retries_a_failed_sync_on_a_cached_read() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "000-222-333-00000",
                TinState::Approved,
            );
            with_database(|db| {
                db.conn_for_tests()
                    .execute(
                        "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
                        rusqlite::params![
                            "00022233300001",
                            rusqlite::types::Value::Blob(vec![255]),
                        ],
                    )
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();

            let first = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(first["sync_error"], ACCOUNT_PROFILE_SYNC_ERROR);
            let still_broken = call_verb("account_tins", vec![json!(60)]).unwrap();
            assert_eq!(still_broken["sync_error"], ACCOUNT_PROFILE_SYNC_ERROR);
            assert_eq!(still_broken["sync_changed"], false);

            with_database(|db| {
                db.conn_for_tests()
                    .execute("DELETE FROM profiles WHERE tin = '00022233300001'", [])
                    .map_err(|error| HostError::new(error.to_string()))?;
                Ok(())
            })
            .unwrap();
            let repaired = call_verb("account_tins", vec![json!(60)]).unwrap();
            assert!(repaired["sync_error"].is_null(), "{repaired}");
            assert_eq!(repaired["sync_changed"], true);
            with_database(|db| {
                assert!(db.get_profile("00022233300000").unwrap().is_some());
                assert!(db.get_profile("00022233300001").unwrap().is_none());
                Ok(())
            })
            .unwrap();
        });
    }

    /// A details edit round-trips end to end: the save enqueues, the drain's
    /// PUT reaches the account, the outbox empties and the profile reads as
    /// saved. The drain runs its token work inside the send's context exactly
    /// as an account_tins read does; without it the credential layer answers
    /// SignedOut on the drain's own thread.
    #[test]
    fn details_edit_drains_to_the_account() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.seed_details("12345678800000", &[("zip_code", "1100")]);
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            ok(
                update_branch,
                vec![
                    json!("12345678800000"),
                    json!({"fields": {"zip_code": "1111"}}),
                ],
            );
            with_database(|db| {
                assert_eq!(
                    bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .len(),
                    1,
                    "the edit queues one write"
                );
                Ok(())
            })
            .unwrap();
            let mut puts = mock.details_puts();
            for _ in 0..100 {
                if puts > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert_eq!(puts, 1, "the drain writes the edit to the account");
            with_database(|db| {
                assert!(
                    bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty(),
                    "the answered write leaves the outbox"
                );
                let memory =
                    bir_core::account_details::memory_read(db.connection(), "12345678800000")
                        .unwrap()
                        .unwrap();
                assert_eq!(memory.version, 2, "the base moves to the written version");
                assert_eq!(memory.base.zip_code.as_deref(), Some("1111"));
                let state = profile_details_state_value(db, "12345678800000").unwrap();
                let state = crate::bir_module::to_json(&state);
                assert_eq!(state["pending_write"], false);
                assert_eq!(state["on_account"], true);
                Ok(())
            })
            .unwrap();
        });
    }

    /// The blank-write probe against today's strip-empty server (before
    /// buwiz-com#127): the server drops the empty string, the client accepts
    /// the answer it got, and neither the drain nor the next sync queues the
    /// blank again. The branch ends inherited, exactly what an account with
    /// no answer for the key means.
    #[test]
    fn a_blank_branch_write_does_not_requeue_against_a_strip_empty_server() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::{MockOptions, TinState};
        setup();
        add_branch("00001");
        against_the_account_with(
            MockOptions {
                strip_empty_branch_facts: true,
                ..MockOptions::default()
            },
            |mock| {
                mock.add_tin(
                    "filer@example.test",
                    "123-456-788-00000",
                    TinState::Approved,
                );
                mock.add_tin(
                    "filer@example.test",
                    "123-456-788-00001",
                    TinState::Approved,
                );
                let list = call_verb("account_tins", vec![json!(0)]).unwrap();
                assert_eq!(list["sync_changed"], true);
                let branch = "12345678800001";
                ok(
                    update_branch,
                    vec![json!(branch), json!({"fields": {"email": ""}})],
                );
                let mut puts = mock.details_puts();
                for _ in 0..100 {
                    if puts > 0 {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    puts = mock.details_puts();
                }
                assert!(puts > 0, "the blank write drains");
                let settled = puts;
                std::thread::sleep(std::time::Duration::from_millis(500));
                with_database(|db| {
                    assert!(
                        bir_core::account_details::outbox_list(db.connection())
                            .unwrap()
                            .is_empty(),
                        "the answered write leaves the outbox"
                    );
                    let memory = bir_core::account_details::memory_read(db.connection(), branch)
                        .unwrap()
                        .unwrap();
                    assert_eq!(
                        memory.base.email, None,
                        "the agreed state is what the server kept, not the sent blank"
                    );
                    let resolved = db.get_branch(branch).unwrap().unwrap();
                    assert!(
                        resolved.facts[&bir_core::tax_profile::BranchField::Email].inherited,
                        "the dropped blank is accepted as absence: the branch inherits again"
                    );
                    assert_eq!(
                        resolved.facts[&bir_core::tax_profile::BranchField::Email].value,
                        "office@example.com"
                    );
                    Ok(())
                })
                .unwrap();
                let list = call_verb("account_tins", vec![json!(0)]).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(800));
                assert_eq!(
                    mock.details_puts(),
                    settled,
                    "no sync re-queues the blank the strip-empty server dropped"
                );
            },
        );
    }

    /// The same blank write against the buwiz-com#127 server: the branch
    /// row's empty string is kept, the agreed state is the blank, and a fresh
    /// read still shows the branch's own blank answer — no inheritance, no
    /// re-queue either.
    #[test]
    fn a_blank_branch_write_round_trips_against_a_keep_empty_server() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        add_branch("00001");
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00001",
                TinState::Approved,
            );
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            let branch = "12345678800001";
            ok(
                update_branch,
                vec![json!(branch), json!({"fields": {"email": ""}})],
            );
            let mut puts = mock.details_puts();
            for _ in 0..100 {
                if puts > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert!(puts > 0, "the blank write drains");
            let settled = puts;
            std::thread::sleep(std::time::Duration::from_millis(500));
            with_database(|db| {
                assert!(
                    bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty()
                );
                let memory = bir_core::account_details::memory_read(db.connection(), branch)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    memory.base.email.as_deref(),
                    Some(""),
                    "the kept blank is the agreed state"
                );
                let resolved = db.get_branch(branch).unwrap().unwrap();
                assert!(
                    !resolved.facts[&bir_core::tax_profile::BranchField::Email].inherited,
                    "the blank stays the branch's own answer"
                );
                assert_eq!(
                    resolved.facts[&bir_core::tax_profile::BranchField::Email].value,
                    ""
                );
                Ok(())
            })
            .unwrap();
            let _ = call_verb("account_tins", vec![json!(0)]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(800));
            assert_eq!(
                mock.details_puts(),
                settled,
                "a kept blank never re-queues either"
            );
        });
    }

    /// The refused-value probe: the agreed ZIP is 1100 and the person types
    /// the invalid `abcd`. The write carries the last agreed fallback, the
    /// server's answer is 1100, and applying that answer must not erase the
    /// typed value — the refusal notice asks the person to correct exactly
    /// it. The answer is still the agreed state.
    #[test]
    fn a_refused_typed_value_survives_the_answer_that_carried_its_fallback() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.seed_details("12345678800000", &[("zip_code", "1100")]);
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            ok(
                update_branch,
                vec![
                    json!("12345678800000"),
                    json!({"fields": {"zip_code": "abcd"}}),
                ],
            );
            let mut puts = mock.details_puts();
            for _ in 0..100 {
                if puts > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert!(puts > 0, "the refused write drains with its fallback");
            std::thread::sleep(std::time::Duration::from_millis(500));
            with_database(|db| {
                assert!(
                    bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty(),
                    "the answered write leaves the outbox"
                );
                let memory =
                    bir_core::account_details::memory_read(db.connection(), "12345678800000")
                        .unwrap()
                        .unwrap();
                assert_eq!(
                    memory.base.zip_code.as_deref(),
                    Some("1100"),
                    "the answer is recorded as the agreed state"
                );
                let raw: String = db
                    .connection()
                    .query_row(
                        "SELECT data_json FROM profiles WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let facts: serde_json::Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(
                    facts["zip_code"].as_str(),
                    Some("abcd"),
                    "the typed value survives the answer that carried its fallback"
                );
                let notice: Option<String> = db
                    .connection()
                    .query_row(
                        "SELECT notice_json FROM details_sync WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let notice = notice.expect("the refusal notice is written");
                assert!(
                    notice.contains("zip_code"),
                    "the notice names the refused field"
                );
                Ok(())
            })
            .unwrap();
        });
    }

    /// The server-side refusal probe: the account refused a typed phone the
    /// client validation passes (rule drift — the phone here is valid on the
    /// client by design, so only the carried refusal can protect it). The
    /// bad-field swap rewrote the outbox to the last agreed fallback with the
    /// refusal riding inside the stored payload; this seed is exactly that
    /// post-refusal state. The retry's answer then carries the fallback, and
    /// applying it must skip the carried field: the typed value and its
    /// notice survive while the answer is still recorded as agreed.
    #[test]
    fn a_server_side_refusal_survives_the_retry_that_carries_the_fallback() {
        let _turn = crate::session::test_turn();
        use bir_core::account_details as ad;
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.seed_details(
                "12345678800000",
                &[("zip_code", "1100"), ("phone", "09171234567")],
            );
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            let puts_before = mock.details_puts();
            with_database(|db| {
                let memory = ad::memory_read(db.connection(), "12345678800000")
                    .unwrap()
                    .expect("the first sync writes the agreed state");
                assert_eq!(memory.base.phone.as_deref(), Some("09171234567"));
                // The retry's payload: the last agreed fallback in every
                // field, the refusal carried inside the stored payload.
                let mut payload = memory.base.clone();
                payload.phone = Some("09171234567".to_owned());
                ad::outbox_upsert_with_refusals(
                    db.connection(),
                    "12345678800000",
                    &payload,
                    memory.version,
                    &[(
                        "phone".to_owned(),
                        "The phone number must be a Philippine mobile or landline number."
                            .to_owned(),
                    )],
                )
                .unwrap();
                // The typed value waits on the device, as the write path
                // promised the person.
                let raw: String = db
                    .connection()
                    .query_row(
                        "SELECT data_json FROM profiles WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let mut facts: serde_json::Value = serde_json::from_str(&raw).unwrap();
                facts["phone"] = json!("09221234567");
                db.connection()
                    .execute(
                        "UPDATE profiles SET data_json = ?1 WHERE tin = '12345678800000'",
                        rusqlite::params![facts.to_string()],
                    )
                    .unwrap();
                Ok(())
            })
            .unwrap();
            kick_details_drain();
            let mut puts = mock.details_puts();
            for _ in 0..100 {
                if puts > puts_before {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert!(puts > puts_before, "the carried write drains its fallback");
            for _ in 0..100 {
                let done =
                    with_database(|db| Ok(ad::outbox_list(db.connection()).unwrap().is_empty()))
                        .unwrap();
                if done {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            with_database(|db| {
                assert!(
                    ad::outbox_list(db.connection()).unwrap().is_empty(),
                    "the answered retry leaves the outbox"
                );
                let memory = ad::memory_read(db.connection(), "12345678800000")
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    memory.base.phone.as_deref(),
                    Some("09171234567"),
                    "the answer is recorded as the agreed state"
                );
                let raw: String = db
                    .connection()
                    .query_row(
                        "SELECT data_json FROM profiles WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let facts: serde_json::Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(
                    facts["phone"].as_str(),
                    Some("09221234567"),
                    "the typed value survives the retry's answer"
                );
                let notice: Option<String> = db
                    .connection()
                    .query_row(
                        "SELECT notice_json FROM details_sync WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let notice = notice.expect("the carried refusal writes its notice");
                assert!(
                    notice.contains("phone"),
                    "the notice names the carried field"
                );
                Ok(())
            })
            .unwrap();
        });
    }

    /// The in-flight race probe: the agreed ZIP is 1100 and the person types
    /// 1101; the write flies, and the server — scripted strict, the rule-drift
    /// case — refuses the ZIP after a pause that holds the flight open. While
    /// the answer is still out the person edits the email: that edit is a newer
    /// decision than anything the step read. The refusal must merge into only
    /// the ZIP it names — the email edit survives the rewrite and is sent next.
    #[test]
    fn a_newer_edit_survives_the_bad_field_answer_of_the_write_it_interrupted() {
        let _turn = crate::session::test_turn();
        use bir_core::account_details as ad;
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.seed_details(
                "12345678800000",
                &[("zip_code", "1100"), ("email", "old@example.com")],
            );
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            mock.refuse_next_details_put("12345678800000", "zip_code", 1500);
            ok(
                update_branch,
                vec![
                    json!("12345678800000"),
                    json!({"fields": {"zip_code": "1101"}}),
                ],
            );
            // Wait for the write to be in flight — the mock is holding its
            // refusal answer open, and the lock-free counter is the only
            // signal that does not wait on the state lock the answer holds —
            // then make the newer edit.
            let mut in_flight = mock.scripted_refusals_started();
            for _ in 0..100 {
                if in_flight > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
                in_flight = mock.scripted_refusals_started();
            }
            assert!(in_flight > 0, "the first write is in flight");
            ok(
                update_branch,
                vec![
                    json!("12345678800000"),
                    json!({"fields": {"email": "new@example.com"}}),
                ],
            );
            // The refusal arrives, the rewrite runs, the retry drains. Wait
            // for the outbox to empty.
            for _ in 0..200 {
                let done =
                    with_database(|db| Ok(ad::outbox_list(db.connection()).unwrap().is_empty()))
                        .unwrap();
                if done {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            with_database(|db| {
                assert!(
                    ad::outbox_list(db.connection()).unwrap().is_empty(),
                    "the writes drain"
                );
                Ok(())
            })
            .unwrap();
            // The server end state proves the rewrite kept the newer edit:
            // the email the person typed during the flight is what the
            // account now holds. The ZIP the server refused is the fallback
            // it last agreed, and the typed ZIP waits on the device with its
            // notice.
            let server = mock.read_details("12345678800000");
            assert_eq!(
                server["email"].as_str(),
                Some("new@example.com"),
                "the in-flight edit is sent next, not erased by the rewrite"
            );
            assert_eq!(
                server["zip_code"].as_str(),
                Some("1100"),
                "the refused field carries its fallback until corrected"
            );
            with_database(|db| {
                let raw: String = db
                    .connection()
                    .query_row(
                        "SELECT data_json FROM profiles WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let facts: serde_json::Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(
                    facts["zip_code"].as_str(),
                    Some("1101"),
                    "the typed ZIP survives locally"
                );
                assert_eq!(
                    facts["email"].as_str(),
                    Some("new@example.com"),
                    "the newer edit was never rewritten away locally either"
                );
                let notice: Option<String> = db
                    .connection()
                    .query_row(
                        "SELECT notice_json FROM details_sync WHERE tin = '12345678800000'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                let notice = notice.expect("the refusal notice is written");
                assert!(notice.contains("zip_code"), "the notice names the ZIP");
                Ok(())
            })
            .unwrap();
        });
    }

    /// Putting back one merged field removes that field's notice only; every
    /// other dropped or refused value remains visible for its own answer.
    #[test]
    fn putting_back_one_merged_value_keeps_the_other_notices() {
        use bir_core::account_details as ad;
        setup();
        let base = ad::DetailsValues {
            taxpayer_type: Some("corporation".to_owned()),
            registered_address: Some("1 Example Street, Pasig".to_owned()),
            zip_code: Some("1600".to_owned()),
            rdo_code: Some("040".to_owned()),
            phone: Some("0280000000".to_owned()),
            email: Some("office@example.com".to_owned()),
            ..Default::default()
        };
        with_database(|db| {
            bir_core::account_details_sync::write_memory_full(
                db.connection(),
                HEAD,
                "row-1",
                1,
                &base,
                Some("Example Trading Corp"),
                Some("unverified"),
            )
            .map_err(|error| HostError::new(error.to_string()))?;
            ad::memory_notice_write(
                db.connection(),
                HEAD,
                Some(&json!({
                    "zip_code": {"kind": "merge", "dropped": "1700", "kept": "1600"},
                    "email": {"kind": "merge", "dropped": "branch@example.com", "kept": "office@example.com"}
                })),
            )
            .map_err(|error| HostError::new(error.to_string()))?;
            Ok(())
        })
        .unwrap();

        ok(
            profile_details_merge_apply,
            vec![json!(HEAD), json!("zip_code")],
        );
        with_database(|db| {
            let notice = ad::memory_read(db.connection(), HEAD)
                .unwrap()
                .and_then(|memory| memory.notice)
                .expect("the other notice stays");
            assert!(notice.get("zip_code").is_none(), "{notice}");
            assert!(notice.get("email").is_some(), "{notice}");
            let zip: Option<String> = db
                .connection()
                .query_row(
                    "SELECT json_extract(data_json, '$.zip_code') FROM profiles WHERE tin = ?1",
                    [HEAD],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(zip.as_deref(), Some("1700"));
            Ok(())
        })
        .unwrap();
    }

    /// A conflict retry must not send this device's untouched type back over
    /// another device's newer type. The server's current value stays for every
    /// field this device did not change; only the device's own ZIP edit retries.
    #[test]
    fn a_conflict_retry_keeps_the_server_type_when_this_device_did_not_edit_it() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            mock.seed_details(
                "12345678800000",
                &[("taxpayer_type", "individual"), ("zip_code", "1100")],
            );
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);
            // Another device changes only the type after this device's last
            // sync but before its PUT arrives. Seeding before the local edit
            // makes the first PUT's stale base version conflict deterministically.
            mock.seed_details("12345678800000", &[("taxpayer_type", "corporation")]);
            ok(
                update_branch,
                vec![
                    json!("12345678800000"),
                    json!({"fields": {"zip_code": "1111"}}),
                ],
            );
            let mut puts = mock.details_puts();
            for _ in 0..120 {
                if puts >= 2 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert!(
                puts >= 2,
                "the conflicted write must retry after the merge (puts {puts})"
            );
            let mut drained = false;
            for _ in 0..100 {
                with_database(|db| {
                    drained = bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty();
                    Ok(())
                })
                .unwrap();
                if drained {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            assert!(drained, "the retried write reaches the account");
            with_database(|db| {
                assert!(
                    bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty(),
                    "the retried write reaches the account"
                );
                let memory =
                    bir_core::account_details::memory_read(db.connection(), "12345678800000")
                        .unwrap()
                        .unwrap();
                assert_eq!(
                    memory.base.taxpayer_type.as_deref(),
                    Some("corporation"),
                    "the server's newer type is not reverted"
                );
                assert_eq!(memory.base.zip_code.as_deref(), Some("1111"));
                Ok(())
            })
            .unwrap();
        });
    }

    /// D2 moves the ZIP to version 2 while D1's rename-only write is still at
    /// version 1. The conflict merge must keep and rebase the rename instead
    /// of deleting its row because the details half converged.
    #[test]
    fn a_conflicted_rename_only_write_is_rebased_and_retried() {
        let _turn = crate::session::test_turn();
        use bir_core::mock_account::TinState;
        setup();
        let branch = "12345678800001";
        ok(
            create_branch,
            vec![
                json!(ROOT),
                json!({"branch_code": "00001", "name": "SYNTHETIC TAXPAYER", "fields": {"zip_code": "1700"}}),
            ],
        );
        against_the_account(|mock| {
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00001",
                TinState::Unverified,
            );
            mock.seed_details("12345678800001", &[("zip_code", "1700")]);
            let list = call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(list["sync_changed"], true);

            // Another device saves ZIP v2 before this device's v1 rename reaches
            // the account, making the first PUT conflict deterministically.
            mock.seed_details("12345678800001", &[("zip_code", "2222")]);
            ok(
                update_branch,
                vec![json!(branch), json!({"name": "User Renamed Branch"})],
            );
            let mut puts = mock.details_puts();
            for _ in 0..120 {
                if puts >= 2 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                puts = mock.details_puts();
            }
            assert!(
                puts >= 2,
                "the conflicted rename must be rebased and retried (puts {puts})"
            );
            let mut drained = false;
            for _ in 0..100 {
                with_database(|db| {
                    drained = bir_core::account_details::outbox_list(db.connection())
                        .unwrap()
                        .is_empty();
                    Ok(())
                })
                .unwrap();
                if drained {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            assert!(drained, "the rebased rename reaches the account");
            let rows = mock.tins_of("filer@example.test");
            let row = rows
                .iter()
                .find(|(_, tin, _, _)| tin == "123-456-788-00001")
                .expect("the branch row is on the account");
            assert_eq!(row.2, "User Renamed Branch");
            with_database(|db| {
                let memory = bir_core::account_details::memory_read(db.connection(), branch)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    memory.base.zip_code.as_deref(),
                    Some("2222"),
                    "the retry keeps the other device's newer ZIP"
                );
                Ok(())
            })
            .unwrap();
        });
    }

    /// The type and the birth date are the taxpayer's: the drain's conflict
    /// merge measures them against the root's agreed memory (head office
    /// first), never the branch row's own stale details, or a branch could
    /// flip the root's type back.
    #[test]
    fn the_conflict_merge_takes_the_type_from_the_root_not_the_branch() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        // The root agreed corporation on the head office; the branch's memory
        // is the stale individual both devices started from.
        let head = ad::DetailsValues {
            taxpayer_type: Some("corporation".to_owned()),
            birth_date: None,
            ..Default::default()
        };
        ad::memory_write(conn, "12345678800000", Some("row-head"), 3, &head).unwrap();
        let branch = ad::DetailsValues {
            taxpayer_type: Some("individual".to_owned()),
            birth_date: Some("1990-01-02".to_owned()),
            ..Default::default()
        };
        ad::memory_write(conn, "12345678800001", Some("row-branch"), 2, &branch).unwrap();
        let (agreed_type, agreed_birth) =
            root_memory_type_birth(conn, "12345678800001").expect("the root remembers a type");
        assert_eq!(agreed_type.as_deref(), Some("corporation"));
        assert_eq!(agreed_birth, None, "a corporation carries no birth date");
    }

    /// Corrupt local state with a short details key is skipped, never a panic
    /// in the drain's type/birth lookup.
    #[test]
    fn a_short_details_key_does_not_panic_the_type_lookup() {
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        db.connection()
            .execute(
                "INSERT INTO details_sync (tin, base_json) VALUES ('short', '{}')",
                [],
            )
            .unwrap();
        assert_eq!(root_memory_type_birth(db.connection(), "short"), None);
        assert_eq!(root_memory_type_birth(db.connection(), "éééééx"), None);
    }

    /// The backoff: a row that never failed is ready at once; after a failed
    /// attempt it waits out the doubling delay counted from its queue time.
    #[test]
    fn a_failed_row_backs_off_and_a_fresh_edit_retries_at_once() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params!["12345678800000", r#"{"full_name": "AlphaServices"}"#],
        )
        .unwrap();
        let values = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        ad::memory_write(conn, "12345678800000", Some("row-1"), 1, &values).unwrap();
        ad::outbox_upsert(conn, "12345678800000", &values, 1).unwrap();
        let suppress = std::collections::BTreeSet::new();
        assert!(
            drain_step_read(&db, &suppress).unwrap().is_some(),
            "a row that never failed reads at once"
        );

        // One failure: the row waits out its backoff instead of reading again.
        ad::outbox_attempt(conn, "12345678800000").unwrap();
        assert!(
            drain_step_read(&db, &suppress).unwrap().is_none(),
            "a failed row backs off"
        );

        // A fresh edit re-queues with a new queue time, but the attempts stay,
        // so the wait is still measured; once it passes the row reads again.
        conn.execute(
            "UPDATE details_outbox SET enqueued_at = datetime('now', '-10 seconds')",
            [],
        )
        .unwrap();
        assert!(
            drain_step_read(&db, &suppress).unwrap().is_some(),
            "the row reads again once its backoff has passed"
        );
    }

    /// A missing `full_name` is simply no rename candidate. It is not a missing
    /// profile, and the queued details write stays queued for its own PUT.
    #[test]
    fn a_null_profile_name_still_drains_instead_of_dropping_the_edit() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        let tin = "12345678800000";
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![tin, r#"{}"#],
        )
        .unwrap();
        let values = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        ad::memory_write(conn, tin, Some("row-1"), 1, &values).unwrap();
        ad::outbox_upsert(conn, tin, &values, 1).unwrap();

        let step = drain_step_read(&db, &std::collections::BTreeSet::new())
            .unwrap()
            .expect("a NULL full_name does not look like a deleted profile");
        assert_eq!(step.sent_registered_name, None);
        assert_eq!(step.payload_values.zip_code.as_deref(), Some("1111"));
        assert_eq!(ad::outbox_list(conn).unwrap().len(), 1);
    }

    /// A taxpayer-level save copies its name into every branch's `full_name`
    /// for legacy readers. Neither that copy nor a branch settings label by
    /// itself is a branch rename, so a type-only taxpayer save cannot overwrite
    /// the account row's branch name.
    #[test]
    fn a_copied_taxpayer_name_is_not_sent_as_a_branch_rename() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        let tin = "12345678800001";
        conn.execute(
            "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                tin,
                r#"{"full_name":"Acme","zip_code":"1111"}"#,
                r#"{"name":"Acme North Store"}"#
            ],
        )
        .unwrap();
        let values = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        bir_core::account_details_sync::write_memory_full(
            conn,
            tin,
            "row-1",
            1,
            &values,
            Some("Acme North Store"),
            Some("unverified"),
        )
        .unwrap();
        ad::outbox_upsert(conn, tin, &values, 1).unwrap();

        let step = drain_step_read(&db, &std::collections::BTreeSet::new())
            .unwrap()
            .expect("the queued branch details write drains");
        assert_eq!(step.sent_registered_name, None);
        assert!(
            !step
                .payload
                .as_object()
                .unwrap()
                .contains_key("registered_name")
        );
    }

    /// A branch settings label with pending edit provenance is still the
    /// rename source when it differs from the account's agreed name.
    #[test]
    fn an_explicit_branch_rename_is_sent_with_the_details_write() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        let tin = "12345678800001";
        conn.execute(
            "INSERT INTO profiles (tin, data_json, branch_json) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                tin,
                r#"{"full_name":"Acme","zip_code":"1111"}"#,
                r#"{"name":"User Renamed Branch","name_edit_pending":true}"#
            ],
        )
        .unwrap();
        let values = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        bir_core::account_details_sync::write_memory_full(
            conn,
            tin,
            "row-1",
            1,
            &values,
            Some("Acme North Store"),
            Some("unverified"),
        )
        .unwrap();
        ad::outbox_upsert(conn, tin, &values, 1).unwrap();

        let step = drain_step_read(&db, &std::collections::BTreeSet::new())
            .unwrap()
            .expect("the queued branch rename drains");
        assert_eq!(
            step.sent_registered_name.as_deref(),
            Some("User Renamed Branch")
        );
        assert_eq!(
            step.payload.get("registered_name").and_then(Value::as_str),
            Some("User Renamed Branch")
        );
    }

    /// A SQLite error is not proof that the profile is gone. The bad row is
    /// left in place for a later drain and the rows behind it still drain.
    #[test]
    fn a_profile_read_error_skips_that_row_and_keeps_draining() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        let bad = "12345678800000";
        let good = "12345678900000";
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![bad, "not json"],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![good, r#"{"full_name":"Good"}"#],
        )
        .unwrap();
        let values = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        for (tin, row_id) in [(bad, "row-bad"), (good, "row-good")] {
            ad::memory_write(conn, tin, Some(row_id), 1, &values).unwrap();
            ad::outbox_upsert(conn, tin, &values, 1).unwrap();
        }
        conn.execute(
            "UPDATE details_outbox SET enqueued_at = '2024-01-01 00:00:00' WHERE tin = ?1",
            [bad],
        )
        .unwrap();
        conn.execute(
            "UPDATE details_outbox SET enqueued_at = '2024-01-01 00:00:01' WHERE tin = ?1",
            [good],
        )
        .unwrap();

        let step = drain_step_read(&db, &std::collections::BTreeSet::new())
            .unwrap()
            .expect("the readable row behind the bad one drains");
        assert_eq!(step.tin, good);
        assert_eq!(
            ad::outbox_list(conn).unwrap().len(),
            2,
            "the error must not silently delete the bad row's queued write"
        );
    }

    /// An edit saved while its write is in flight re-queues the row, so the
    /// answer's drop must not take the new payload with it: the row survives
    /// with the newer values and is the next write the drain sends.
    #[test]
    fn an_edit_saved_during_an_in_flight_put_is_sent_next() {
        use bir_core::account_details as ad;
        let db = bir_core::db::Database::open_ephemeral().unwrap();
        let conn = db.connection();
        let tin = "12345678800000";
        let answered_put = |version: u64, zip: &str| bir_core::bir_submit::tins::DetailsAnswer {
            version,
            updated_at: None,
            details: json!({"zip_code": zip}),
        };
        let base = ad::DetailsValues {
            zip_code: Some("1100".to_owned()),
            ..Default::default()
        };
        conn.execute(
            "INSERT INTO profiles (tin, data_json) VALUES (?1, ?2)",
            rusqlite::params![tin, r#"{"full_name": "AlphaServices"}"#],
        )
        .unwrap();
        ad::memory_write(conn, tin, Some("row-1"), 1, &base).unwrap();
        let sent = ad::DetailsValues {
            zip_code: Some("1111".to_owned()),
            ..Default::default()
        };
        ad::outbox_upsert(conn, tin, &sent, 1).unwrap();
        let suppress = std::collections::BTreeSet::new();
        let step = drain_step_read(&db, &suppress)
            .unwrap()
            .expect("the queued row reads");
        assert_eq!(step.payload_values.zip_code.as_deref(), Some("1111"));

        // The save lands while the PUT is in flight: the row now carries 1112.
        let newer = ad::DetailsValues {
            zip_code: Some("1112".to_owned()),
            ..Default::default()
        };
        ad::outbox_upsert(conn, tin, &newer, 1).unwrap();
        drain_answer_written(conn, &step, &answered_put(2, "1111")).unwrap();
        let rows = ad::outbox_list(conn).unwrap();
        assert_eq!(
            rows.len(),
            1,
            "the in-flight edit's row survives the answer"
        );
        assert_eq!(rows[0].1.zip_code.as_deref(), Some("1112"));
        assert_eq!(
            rows[0].2, 2,
            "a kept row builds on the version just answered, or its next PUT conflicts for certain"
        );

        // The loop reads it next, and its answer drops the row for good.
        let step = drain_step_read(&db, &suppress)
            .unwrap()
            .expect("the newer row reads");
        assert_eq!(step.payload_values.zip_code.as_deref(), Some("1112"));
        drain_answer_written(conn, &step, &answered_put(3, "1112")).unwrap();
        assert!(ad::outbox_list(conn).unwrap().is_empty());

        // Control: an untouched row drops with the first answer.
        ad::outbox_upsert(conn, tin, &sent, 3).unwrap();
        let step = drain_step_read(&db, &suppress)
            .unwrap()
            .expect("the requeued row reads");
        drain_answer_written(conn, &step, &answered_put(4, "1111")).unwrap();
        assert!(
            ad::outbox_list(conn).unwrap().is_empty(),
            "an unchanged row drops with its answer"
        );
    }

    /// The epoch is checked again after the room lock is held, immediately
    /// before sync writes: a session change in that gap leaves the room
    /// untouched. This uses the real AccountTokens wiring, not the fixed-token
    /// tests' epoch exemption.
    #[test]
    fn account_tins_rechecks_the_epoch_under_the_room_lock_before_sync_writes() {
        use bir_core::mock_account::{MockAccount, MockOptions, TinState};
        let _turn = crate::session::test_turn();
        setup();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mock = runtime
            .block_on(MockAccount::start_with(
                "127.0.0.1:0".parse().unwrap(),
                MockOptions::default(),
            ))
            .unwrap();
        let email = "filer@example.test";
        mock.add_tin(email, "000-222-333-00000", TinState::Approved);
        let access = mock.app_token(email);
        let stored = bir_core::cloud_account::StoredAccount {
            server_url: mock.url(),
            access_token: access,
            refresh_token: "refresh-not-needed-while-access-is-valid".into(),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: "user-filer".into(),
            email: Some(email.into()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        };
        bir_core::account_session::save_stored(&stored).unwrap();
        let owner = crate::session::Owner::of_stored(&stored).unwrap();
        crate::session::CLAIM_SPAWN_SUPPRESSED.store(true, std::sync::atomic::Ordering::SeqCst);
        crate::session::begin_open(owner, 1, crate::session::OpenWhy::SignIn);
        let submitter = Submitter::new(
            bir_core::bir_submit::SubmitConfig::new(&mock.url()).unwrap(),
            Box::new(bir_core::bir_submit::secrets::MemoryStore::default()),
            std::sync::Arc::new(bir_core::account_session::AccountTokens),
        );
        TEST_ACCOUNT_SUBMITTER
            .with(|slot| *slot.borrow_mut() = Some(std::sync::Arc::new(submitter)));
        BEFORE_SYNC_WRITE.lock().unwrap().insert(
            crate::session::snapshot().epoch,
            Box::new(|| {
                crate::session::reset_for_tests();
            }),
        );
        let answer = call_verb("account_tins", vec![json!(0)]);
        TEST_ACCOUNT_SUBMITTER.with(|slot| slot.borrow_mut().take());
        crate::session::reset_for_tests();
        bir_core::account_session::clear_stored().unwrap();
        assert_eq!(
            answer,
            Err("The signed-in account changed; try again.".to_owned())
        );
        with_database(|db| {
            assert!(db.get_profile("00022233300000").unwrap().is_none());
            Ok(())
        })
        .unwrap();
    }

    /// A list that is not complete says nothing about a TIN missing from it:
    /// no `not_activated` row. A link off the account site was never kept.
    #[test]
    fn an_incomplete_list_marks_nothing_not_activated() {
        let body = json!({"profiles":[
            {"tin":"123-456-788-00000","registered_name":"X","status":"needs_fix","can_send":false,"next":"fix",
             "action":{"label":"Fix","url":"https://evil.example/fix"}}
        ]});
        let list = AccountTins::parse(&body, 7);
        let local = [("123456788".to_owned(), "00001".to_owned())];
        let shown = tin_status_list(&list, &local, false, None);
        assert_eq!(shown["complete"], false);
        let rows = shown["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["state"], "fix");
        assert!(rows[0]["action_url"].is_null());
        let complete = AccountTins::parse(
            &json!({"include":"all","profiles":body["profiles"].clone()}),
            7,
        );
        let rows = tin_status_list(&complete, &local, false, None)["rows"].clone();
        assert_eq!(rows[1]["state"], "not_activated");
        assert_eq!(rows[1]["fetched_at"], 7);
    }

    /// The production room branch of the account verbs: with no thread-local test database, the
    /// verb reads the session machine's open room rather than answering that no room is open.
    #[test]
    fn activate_tin_reads_the_session_room_without_a_thread_slot() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                bir_core::platform::set_device_dir_override(None);
                crate::session::reset_for_tests();
            }
        }
        let _turn = crate::session::test_turn();
        let _reset = Reset;
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        let (room, _generation) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        assert!(
            crate::bir_module::thread_database_slot_for_tests().is_none(),
            "this test must exercise the session room, not a thread-local test database"
        );
        ok(
            create_taxpayer,
            vec![
                json!({"tin_root": "123-456-788", "name": "Example Trading Corp", "taxpayer_type": "Corporation", "head_office": {}}),
            ],
        );
        ok(
            create_branch,
            vec![
                json!(ROOT),
                json!({"branch_code": "00001", "name": "Example Store", "fields": {"zip_code": "1700"}}),
            ],
        );
        {
            let db = bir_core::lock_timing::lock(&room).unwrap();
            assert!(
                db.get_profile("12345678800001").unwrap().is_some(),
                "the setup did not land in the session room"
            );
        }
        let replacement_folder = tempfile::tempdir().unwrap();
        let replacement_path = replacement_folder.path().join("replacement.db");
        struct HookReset;
        impl Drop for HookReset {
            fn drop(&mut self) {
                ROOM_SNAPSHOT_TEST_HOOK.with(|slot| slot.borrow_mut().take());
            }
        }
        let _hook_reset = HookReset;
        ROOM_SNAPSHOT_TEST_HOOK.with(|slot| {
            slot.borrow_mut().replace(Box::new(move || {
                let replacement = std::sync::Arc::new(std::sync::Mutex::new(
                    Database::open(&replacement_path).unwrap(),
                ));
                crate::session::swap_room_for_test(replacement, replacement_path, 99);
            }));
        });
        against_the_account(|mock| {
            let row = call_verb("activate_tin", vec![json!("12345678800001")]).unwrap();
            assert_eq!(row["state"], "fix");
            assert_eq!(mock.tax_profile_posts(), 1);
        });
    }

    /// "Activate this TIN to send" posts the profile's kind and registered
    /// name for its 14-digit TIN, and the row comes back to fix; pressed
    /// again, the account's answer is the app's sentence and the list then
    /// shows the row.
    #[test]
    fn activate_tin_posts_the_profiles_kind_and_name() {
        let _turn = crate::session::test_turn();
        setup();
        add_branch("00001");
        add_juana();
        against_the_account(|mock| {
            let row = call_verb("activate_tin", vec![json!("12345678800001")]).unwrap();
            assert_eq!(row["state"], "fix");
            assert_eq!(
                (row["tin_root"].as_str(), row["branch"].as_str()),
                (Some(ROOT), Some("00001"))
            );
            assert!(row["action_url"].as_str().unwrap().ends_with("/verify"));
            call_verb("activate_tin", vec![json!("00012345300000")]).unwrap();
            let held: Vec<(String, String, String)> = mock
                .tins_of("filer@example.test")
                .into_iter()
                .map(|(kind, tin, name, _)| (kind, tin, name))
                .collect();
            assert_eq!(
                held,
                [
                    (
                        "personal".into(),
                        "000-000-000-00000".into(),
                        "TEST TIN".into()
                    ),
                    (
                        "personal".into(),
                        "111-111-114-00000".into(),
                        "TEST TIN".into()
                    ),
                    (
                        "business".into(),
                        "123-456-788-00001".into(),
                        "Example Trading Corp".into()
                    ),
                    (
                        "personal".into(),
                        "000-123-453-00000".into(),
                        "Juana Santos".into()
                    ),
                ]
            );
            assert_eq!(
                call_verb("activate_tin", vec![json!("12345678800001")]),
                Err("This TIN is already on your account, waiting to be verified.".into())
            );
            let list = call_verb("account_tins", vec![json!(60)]).unwrap();
            let states: Vec<&str> = list["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["state"].as_str().unwrap())
                .collect();
            assert_eq!(
                states,
                ["activated", "activated", "fix", "fix", "not_activated"]
            );
            // Only a tax profile on this device, by its 14 digits.
            assert_eq!(
                call_verb("activate_tin", vec![json!("12345678800002")]),
                Err("This tax profile is not on this device.".into())
            );
            assert!(call_verb("activate_tin", vec![json!("123456788")]).is_err());
            assert_eq!(mock.tax_profile_posts(), 3);
        });
    }

    /// An account-synced profile whose type the server did not say cannot
    /// activate: the placeholder type is not a fact the app may post.
    #[test]
    fn activate_tin_stays_closed_until_the_type_is_chosen() {
        let _turn = crate::session::test_turn();
        setup();
        add_branch("00001");
        let handle = database_handle().unwrap();
        let db = bir_core::lock_timing::lock(&handle).unwrap();
        db.conn_for_tests()
            .execute(
                "UPDATE taxpayers
                 SET data_json = json_set(data_json, '$.taxpayer_type_confirmed', json('false'))
                 WHERE tin_root = ?1",
                [ROOT],
            )
            .unwrap();
        drop(db);
        assert_eq!(
            call_verb("activate_tin", vec![json!("12345678800001")]),
            Err("Choose this profile's taxpayer type before activating the TIN.".into())
        );
    }

    /// The one road to `POST /api/tax-profiles`, outside tests, in the
    /// app's Rust (every `src` under `crates/` and `nsh/src`):
    /// - the name `add_account_tin` appears only where it is defined
    ///   (`Submitter::add_account_tin` in bir-submit's tins.rs) and once in
    ///   `activate_tin` (the "Activate this TIN to send" verb), as a call or
    ///   as a path taken as a value alike;
    /// - a `bearer_send` with `POST` to `PLAIN_PATH` or `/api/tax-profiles`
    ///   appears only inside `add_account_tin`.
    ///
    /// So no other path (a profile made or changed, a sign-in, a sync) can
    /// add a TIN to the account. Comments, strings and every `#[cfg(test)]`
    /// item are left out, wherever in the file they are.
    #[test]
    fn only_activate_tin_calls_add_account_tin() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut dirs = vec![root.join("nsh/src")];
        for entry in std::fs::read_dir(root.join("crates")).expect("crates/") {
            dirs.push(entry.expect("a crate").path().join("src"));
        }
        let mut found = Vec::new();
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let file = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .display()
                    .to_string()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&path).expect("a source file");
                found.extend(account_add_roads(&file, &text));
            }
        }
        found.sort();
        assert_eq!(
            found,
            [
                (
                    "crates/bir-app-api/src/tax_profile_module.rs".to_owned(),
                    "activate_tin".to_owned(),
                    "add_account_tin"
                ),
                (
                    "crates/bir-submit/src/tins.rs".to_owned(),
                    "add_account_tin".to_owned(),
                    "POST"
                ),
            ],
            "every road to POST /api/tax-profiles outside tests"
        );
    }

    /// The scanner behind [`only_activate_tin_calls_add_account_tin`] finds
    /// what a first-match cut or a `name(` search would miss.
    #[test]
    fn the_road_scanner_sees_past_test_modules_comments_and_paths() {
        let source = "fn a() {}\r\n\
            #[cfg(test)]\r\n\
            mod early { fn t() { s.add_account_tin(1); } }\r\n\
            // s.add_account_tin(2) in a comment\r\n\
            /* and add_account_tin in a /* nested */ block */\r\n\
            fn b() { let s = \"add_account_tin(\"; let c = '{'; }\r\n\
            pub async fn late<'a>(x: &'a X) {\r\n\
                let f = Submitter::add_account_tin;\r\n\
                x.bearer_send(Method::POST, PLAIN_PATH, None);\r\n\
            }\r\n\
            impl X { pub(crate) fn m(&self) { self.add_account_tin(3) } }\r\n\
            fn c() { let r = br#\"add_account_tin(\"#; let n = ('\\n', '\\n'\"x\", \"add_account_tin\"); let e = '\\''; }\r\n\
            #[cfg(test)]\r\n\
            mod t;\r\n\
            fn d() { self.add_account_tin(5); }\r\n\
            #[cfg(test)]\r\n\
            #[allow(dead_code)]\r\n\
            fn helper() { add_account_tin(4); }\r\n";
        let mut found = account_add_roads("f.rs", source);
        found.sort();
        assert_eq!(
            found,
            [
                ("f.rs".to_owned(), "d".to_owned(), "add_account_tin"),
                ("f.rs".to_owned(), "late".to_owned(), "POST"),
                ("f.rs".to_owned(), "late".to_owned(), "add_account_tin"),
                ("f.rs".to_owned(), "m".to_owned(), "add_account_tin"),
            ]
        );
    }

    /// Every use of the name `add_account_tin` (its definition aside) and
    /// every `bearer_send(.. POST .. /api/tax-profiles ..)` in `text`
    /// outside `#[cfg(test)]` items, comments and strings, each with the
    /// innermost `fn` around it.
    fn account_add_roads(file: &str, text: &str) -> Vec<(String, String, &'static str)> {
        let text = text.replace("\r\n", "\n");
        let blank = blank_out(&text);
        let blank = drop_test_items(&blank);
        let functions = functions_in(&blank);
        let around = |at: usize| {
            functions
                .iter()
                .filter(|(_, open, close)| *open < at && at < *close)
                .max_by_key(|(_, open, _)| *open)
                .map_or_else(|| "(none)".to_owned(), |(name, _, _)| name.clone())
        };
        let mut found = Vec::new();
        for at in words(&blank, "add_account_tin") {
            if blank[..at].trim_end().ends_with("fn") {
                continue;
            }
            found.push((file.to_owned(), around(at), "add_account_tin"));
        }
        for at in words(&blank, "bearer_send") {
            let Some(open) = blank[at..].find('(').map(|i| at + i) else {
                continue;
            };
            let close = matching(&blank, open).unwrap_or(blank.len());
            let arguments = &text[open..close];
            if arguments.contains("POST")
                && (arguments.contains("PLAIN_PATH") || arguments.contains("/api/tax-profiles"))
            {
                found.push((file.to_owned(), around(at), "POST"));
            }
        }
        found
    }

    /// `text` with comments and the insides of string and char literals as
    /// spaces (same byte offsets), so braces and names there count for
    /// nothing.
    fn blank_out(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = bytes.to_vec();
        let mut i = 0;
        let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
            for b in &mut out[from..to] {
                if *b != b'\n' {
                    *b = b' ';
                }
            }
        };
        while i < bytes.len() {
            match bytes[i] {
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    let end = text[i..].find('\n').map_or(bytes.len(), |n| i + n);
                    blank(&mut out, i, end);
                    i = end;
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    let (mut depth, mut j) = (1, i + 2);
                    while j < bytes.len() && depth > 0 {
                        if bytes[j..].starts_with(b"/*") {
                            depth += 1;
                            j += 2;
                        } else if bytes[j..].starts_with(b"*/") {
                            depth -= 1;
                            j += 2;
                        } else {
                            j += 1;
                        }
                    }
                    blank(&mut out, i, j);
                    i = j;
                }
                // A raw string: `r"…"`, `r#"…"#`, and its byte and C forms
                // (`br…`, `cr…`), the `r` starting a token.
                b'r' if (bytes.get(i + 1) == Some(&b'"') || bytes.get(i + 1) == Some(&b'#'))
                    && {
                        let ident =
                            |at: usize| bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_';
                        i == 0
                            || !ident(i - 1)
                            || (matches!(bytes[i - 1], b'b' | b'c') && (i == 1 || !ident(i - 2)))
                    } =>
                {
                    let hashes = bytes[i + 1..].iter().take_while(|b| **b == b'#').count();
                    if bytes.get(i + 1 + hashes) != Some(&b'"') {
                        i += 1;
                        continue;
                    }
                    let closing = format!("\"{}", "#".repeat(hashes));
                    let body = i + 2 + hashes;
                    let end = text[body..]
                        .find(&closing)
                        .map_or(bytes.len(), |n| body + n + closing.len());
                    blank(&mut out, body, end.saturating_sub(closing.len()).max(body));
                    i = end;
                }
                b'"' => {
                    let mut j = i + 1;
                    while j < bytes.len() && bytes[j] != b'"' {
                        j += if bytes[j] == b'\\' { 2 } else { 1 };
                    }
                    blank(&mut out, i + 1, j.min(bytes.len()));
                    i = j + 1;
                }
                b'\'' => {
                    // A char literal ('x', '\n', '\u{..}') or a lifetime ('a).
                    let rest = &text[i + 1..];
                    // Its body: one escape (`\\n`, `\\'`, `\\x41`, `\\u{1F600}`) or
                    // one char, and then the closing quote.
                    let body = match rest.strip_prefix('\\') {
                        Some(escape) if escape.starts_with("u{") => {
                            escape.find('}').map(|close| 1 + close + 1)
                        }
                        Some(escape) if escape.starts_with('x') => Some(1 + 3),
                        Some(escape) => escape.chars().next().map(|c| 1 + c.len_utf8()),
                        None => rest.chars().next().map(char::len_utf8),
                    };
                    let literal = body.filter(|len| {
                        rest.get(*len..)
                            .is_some_and(|after| after.starts_with('\''))
                    });
                    match literal {
                        Some(len) => {
                            blank(&mut out, i + 1, i + 1 + len);
                            i += len + 2;
                        }
                        None => i += 1,
                    }
                }
                _ => i += 1,
            }
        }
        String::from_utf8(out).expect("only ASCII bytes were replaced")
    }

    /// `blank` with every `#[cfg(test)]` item (a module, a fn, a `mod x;`)
    /// turned to spaces, wherever it stands in the file.
    fn drop_test_items(blank: &str) -> String {
        let mut out = blank.to_owned();
        let mut from = 0;
        while let Some(found) = out[from..].find("#[cfg(test)]") {
            let start = from + found;
            let mut at = start + "#[cfg(test)]".len();
            // Further attributes on the same item.
            loop {
                let rest = out[at..].trim_start();
                at = out.len() - rest.len();
                if rest.starts_with("#[") {
                    at = matching(&out, at + 1).map_or(out.len(), |close| close + 1);
                } else {
                    break;
                }
            }
            let semicolon = out[at..].find(';').map(|n| at + n);
            let brace = out[at..].find('{').map(|n| at + n);
            let end = match (brace, semicolon) {
                (Some(open), Some(semi)) if semi < open => semi + 1,
                (Some(open), _) => matching(&out, open).map_or(out.len(), |close| close + 1),
                (None, Some(semi)) => semi + 1,
                (None, None) => out.len(),
            };
            let spaces: String = out[start..end]
                .chars()
                .map(|c| if c == '\n' { '\n' } else { ' ' })
                .collect();
            out.replace_range(start..end, &spaces);
            from = end;
        }
        out
    }

    /// Every `fn` with a body in `blank`: its name and its braces' offsets.
    fn functions_in(blank: &str) -> Vec<(String, usize, usize)> {
        let mut functions = Vec::new();
        for at in words(blank, "fn") {
            let name: String = blank[at + 2..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() {
                continue;
            }
            let after = at + 2;
            let open = blank[after..].find('{').map(|n| after + n);
            let semi = blank[after..].find(';').map(|n| after + n);
            if let Some(open) = open.filter(|open| semi.is_none_or(|semi| *open < semi))
                && let Some(close) = matching(blank, open)
            {
                functions.push((name, open, close));
            }
        }
        functions
    }

    /// The offsets of `word` in `blank` as a whole identifier.
    fn words<'a>(blank: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
        let ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        blank
            .match_indices(word)
            .map(|(at, _)| at)
            .filter(move |at| {
                !ident(blank[..*at].chars().next_back())
                    && !ident(blank[at + word.len()..].chars().next())
            })
    }

    /// The offset of the bracket closing the one at `open` (`{`, `(` or
    /// `[`), counting only its own kind.
    fn matching(blank: &str, open: usize) -> Option<usize> {
        let bytes = blank.as_bytes();
        let (opening, closing) = match bytes[open] {
            b'{' => (b'{', b'}'),
            b'(' => (b'(', b')'),
            b'[' => (b'[', b']'),
            _ => return None,
        };
        let mut depth = 0;
        for (i, b) in bytes.iter().enumerate().skip(open) {
            if *b == opening {
                depth += 1;
            } else if *b == closing {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        None
    }

    /// Making, changing and listing tax profiles never adds a TIN to the
    /// account: only "Activate this TIN to send" posts.
    #[test]
    fn profile_creation_never_posts() {
        let _turn = crate::session::test_turn();
        against_the_account(|mock| {
            setup();
            add_branch("00001");
            add_juana();
            ok(
                update_taxpayer,
                vec![json!(ROOT), json!({"name": "Example Trading Corporation"})],
            );
            ok(
                update_branch,
                vec![
                    json!("12345678800001"),
                    json!({"name": "Example Store Two"}),
                ],
            );
            ok(list_taxpayers_fn, vec![]);
            call_verb("account_tins", vec![json!(0)]).unwrap();
            assert_eq!(mock.tax_profile_posts(), 0, "no profile change posts");
            assert_eq!(
                mock.tins_of("filer@example.test").len(),
                2,
                "only the two seeded test roots: nothing was added"
            );
            call_verb("activate_tin", vec![json!(HEAD)]).unwrap();
            assert_eq!(mock.tax_profile_posts(), 1);
        });
    }

    fn list_taxpayers_fn(_: &HostArguments) -> HostResult {
        list_taxpayers()
    }

    /// The production room branch of the account verbs' snapshot: with a real room in the
    /// machine snapshot, the room Arc the verb uses is that room, never a test database slot.
    #[test]
    fn account_room_snapshot_uses_the_open_room_handle() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let (handle, _generation) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        let (snap, got) = account_room_snapshot().expect("the open room did not snapshot");
        assert!(
            snap.room.is_some(),
            "the test did not drive the production branch"
        );
        assert!(
            std::sync::Arc::ptr_eq(&got, &handle),
            "the verb would use a different database from the open room"
        );
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }

    /// The verb itself drives the production room branch: with a real room open, the local
    /// branches it compares the account rows against come from that room's database.
    #[test]
    fn account_tins_through_the_production_room_branch() {
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let (_handle, _generation) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "123-456-788",
                "name": "Example Trading Corp",
                "taxpayer_type": "Corporation",
                "head_office": {}
            })],
        );
        add_branch("00001");
        against_the_account(|mock| {
            use bir_core::mock_account::TinState;
            mock.add_tin(
                "filer@example.test",
                "123-456-788-00000",
                TinState::Approved,
            );
            let list = call_verb("account_tins", vec![json!(0)])
                .expect("the production room account verb failed");
            let rows = list["rows"].as_array().unwrap();
            assert!(
                rows.iter().any(|row| {
                    row["tin_root"] == ROOT
                        && row["branch"] == "00000"
                        && row["state"] == "activated"
                }),
                "the account row did not list: {list}"
            );
            assert!(
                rows.iter().any(|row| {
                    row["tin_root"] == ROOT
                        && row["branch"] == "00001"
                        && row["state"] == "not_activated"
                }),
                "the room branch row did not list: {list}"
            );
        });
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }

    /// Row 8, made non-vacuous: the room changes BETWEEN the verb's snapshot and the read. The
    /// read must use the verb's OWN snapshot — the room it captured — never the machine's room
    /// of now: a re-read would pair the old owner and epoch with the NEW room. Positive control:
    /// a same-room read still answers the room.
    #[test]
    fn the_one_snapshot_open_reads_the_verbs_own_room_after_a_switch() {
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        // two layouts: one path one handle — the same file would be the same Arc and no
        // room change at all
        let layout_a = bir_core::rooms::Layout::at(folder.path().join("a"));
        let layout_b = bir_core::rooms::Layout::at(folder.path().join("b"));
        std::fs::create_dir_all(layout_a.device_dir()).unwrap();
        std::fs::create_dir_all(layout_b.device_dir()).unwrap();
        let (room_a, _generation_a) = crate::session::open_legacy_in_place_for_test(
            &layout_a,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        let verbs_snap = crate::session::snapshot();
        assert!(
            std::sync::Arc::ptr_eq(&verbs_snap.room.as_ref().unwrap().0, &room_a),
            "the test did not capture the first room"
        );
        // the switch: the machine moves to another owner's room before the read
        let (room_b, _generation_b) = crate::session::open_legacy_in_place_for_test(
            &layout_b,
            "user-b".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        assert!(
            !std::sync::Arc::ptr_eq(&room_a, &room_b),
            "the test did not drive a room change"
        );
        let read = crate::bir_module::open_database_slot_for(&verbs_snap)
            .expect("the verb's snapshot did not open");
        assert!(
            std::sync::Arc::ptr_eq(&read, &room_a),
            "the read must use the verb's own snapshot — a re-read pairs the old epoch with the new room"
        );
        assert!(
            !std::sync::Arc::ptr_eq(&read, &room_b),
            "the read followed the machine's room of now"
        );
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }

    /// Single-room and bypass runs have no room Arc. The account verbs use the same database
    /// slot as the other host verbs instead of failing with "no room is open".
    #[test]
    fn account_room_snapshot_uses_the_database_slot_without_a_room() {
        let _turn = crate::session::test_turn();
        crate::session::reset_for_tests();
        use_ephemeral_database();
        let handle = crate::bir_module::open_database_slot().unwrap();
        let (snap, got) = account_room_snapshot().expect("single-room database was not usable");
        assert!(
            snap.room.is_none(),
            "the test did not drive the no-room path"
        );
        assert!(std::sync::Arc::ptr_eq(&got, &handle));
    }

    /// Both verbs need the filing data open (signed in), and then ask
    /// nothing of the account.
    #[test]
    fn the_account_verbs_need_the_data_open() {
        setup();
        against_the_account(|mock| {
            crate::account_gate::force_locked(|| {
                for (verb, value) in [("account_tins", json!(0)), ("activate_tin", json!(HEAD))] {
                    assert_eq!(
                        call_verb(verb, vec![value]),
                        Err(crate::account_gate::LOCKED_MESSAGE.into()),
                        "{verb}"
                    );
                }
            });
            assert_eq!(mock.tax_profile_posts(), 0);
        });
    }

    /// Without a client installed, a test reaches no account server.
    #[test]
    fn the_account_verbs_reach_no_server_in_tests() {
        if crate::test_isolation::isolate() {
            return;
        }
        setup();
        assert_eq!(
            call_verb("account_tins", vec![json!(0)]),
            Err("The Buwiz account is not available in tests.".into())
        );
    }

    /// F4: the write itself is refused after the room changed — B's completed consent never lands
    /// in A's room, even though the thread still holds A's Arc.
    #[test]
    fn oauth_grant_is_not_written_after_the_room_changed() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let (handle, first) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        // The room changes (a sign-out and a sign-in) while the consent is still open in the browser.
        crate::session::close(crate::session::Reason::SignOut);
        let (_other, _second) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-b".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        let written = persist_oauth_grant_for(
            &handle,
            HEAD,
            "receipts@example.com",
            "access-x",
            "refresh-x",
            Some(first),
        );
        assert!(
            matches!(&written, Err(error) if error.message().contains("the room changed")),
            "the grant write was not refused after the room changed"
        );
        {
            let guard = bir_core::lock_timing::lock(&handle).unwrap();
            assert!(
                guard
                    .inbox_oauth_tokens("receipts@example.com")
                    .unwrap()
                    .is_none(),
                "B's grant was written into A's room after the switch"
            );
        }
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }

    /// §A.8: an OAuth (or verify, or check) thread's result is dropped after the room changed — never
    /// written into the new room — and passes through while the room is still the thread's own.
    #[test]
    fn oauth_result_dropped_after_the_room_changed() {
        // The room slot and its generation are process-wide: without the turn any other test's
        // open or close moves the generation under this one, and the pass-through arm drops a
        // result that was never stale — the flake the suites saw.
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        // The legacy-in-place open populates the slot without the claim guard (legacy mode); every
        // open is a new generation, as a sign-out and sign-in makes one.
        let (_handle, first) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            // The room is still the thread's own: the result passes through.
            let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
            sender.send(Ok(HostValue::Null)).unwrap();
            let passed = finish_room_thread(Some(first), receiver, "x").await;
            assert!(
                passed.is_ok(),
                "the result of the room's own thread dropped"
            );
            // The room changed (a close and an open: a new generation): the result is dropped.
            crate::session::close(crate::session::Reason::SignOut);
            let (_handle2, second) = crate::session::open_legacy_in_place_for_test(
                &layout,
                "user-b".into(),
                "https://api.buwiz.test".into(),
            )
            .unwrap();
            assert_ne!(first, second);
            let (sender, receiver) = futures::channel::oneshot::channel::<HostResult>();
            sender.send(Ok(HostValue::Null)).unwrap();
            let dropped = finish_room_thread(Some(first), receiver, "x").await;
            assert!(
                dropped.is_err(),
                "the result was written after the room changed"
            );
        });
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }

    /// #527 box 24: the verb's real workhorse captured its room generation before the browser
    /// flow. When that room closes before the callback answers, the grant is refused and nothing
    /// is written; the same write under the room's current generation is the positive control.
    #[test]
    fn a_late_oauth_bind_after_the_room_closed_is_refused() {
        let _turn = crate::open_room::room_test_turn();
        let folder = tempfile::tempdir().unwrap();
        bir_core::platform::set_device_dir_override(Some(folder.path().to_path_buf()));
        let layout = bir_core::rooms::Layout::at(folder.path().to_path_buf());
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let (first_db, first_generation) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        ok(
            create_taxpayer,
            vec![json!({
                "tin_root": "123-456-788",
                "name": "Example Trading Corp",
                "taxpayer_type": "Corporation",
                "head_office": {"rdo_code": "040", "registered_address": "1 Example Street, Pasig"}
            })],
        );
        crate::session::close(crate::session::Reason::SignOut);
        let (_second_db, second_generation) = crate::session::open_legacy_in_place_for_test(
            &layout,
            "user-a".into(),
            "https://api.buwiz.test".into(),
        )
        .unwrap();
        assert_ne!(first_generation, second_generation);

        TEST_INBOX_OAUTH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                Ok((
                    "receipts@example.com".to_string(),
                    "access-token".to_string(),
                    "refresh-token".to_string(),
                ))
            }));
        });
        let refused = connect_inbox_oauth_run(HEAD, &first_db, Some(first_generation))
            .expect_err("the late bind wrote after its room closed");
        assert!(
            refused.message().contains("room changed"),
            "{}",
            refused.message()
        );
        {
            let guard = first_db.lock().unwrap();
            assert!(
                guard
                    .inbox_oauth_tokens("receipts@example.com")
                    .unwrap()
                    .is_none(),
                "the late bind left a mail grant behind"
            );
        }
        TEST_INBOX_OAUTH.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(|| {
                Ok((
                    "receipts@example.com".to_string(),
                    "access-token".to_string(),
                    "refresh-token".to_string(),
                ))
            }));
        });
        connect_inbox_oauth_run(HEAD, &first_db, Some(second_generation))
            .expect("the positive control binds in the open room");
        {
            let guard = first_db.lock().unwrap();
            assert!(
                guard
                    .inbox_oauth_tokens("receipts@example.com")
                    .unwrap()
                    .is_some(),
                "the positive control wrote no grant"
            );
        }
        crate::session::close(crate::session::Reason::SignOut);
        bir_core::platform::set_device_dir_override(None);
    }
}
