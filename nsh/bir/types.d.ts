// Generated from the Rust modules (the declaration blocks of `bir_app_api::module()`).
// Do not edit. Regenerate with `nsh/bir/regenerate.sh`; a Rust test fails while this file is stale.

export interface HotkeyPreset {
    value: string;
    label: string;
}
export interface SystemInfo {
    os: string;
    arch: string;
    app_version: string;
    database_path: string;
    data_dir: string;
    logs_dir: string;
    /** Null when no global show chord is stored. */
    global_hotkey: string | null;
    hotkey_presets: HotkeyPreset[];
    log_retention_days: number;
    log_retention_choices: number[];
    runtime: string;
}
export interface ProfileSummary {
    id: number;
    tin: string;
    full_name: string;
    rdo_code: string;
    email: string;
    taxpayer_type: string;
    is_vat_registered: boolean;
    is_archived: boolean;
    default_form_type: string;
    applicable_forms: string[];
}
export interface FormCatalogEntry {
    code: string;
    title: string;
    category: string;
    frequency: string;
    requires_employees: boolean;
    is_deprecated: boolean;
}
export function system_info(): SystemInfo;
/** Empty string clears the chord. An unknown key is refused. */
export function set_global_hotkey(combo: string): null;
/** Days of daily log files to keep. Out of range is refused. */
export function set_log_retention(days: number): null;

export interface UpdateStatus {
    /** idle, checking, downloading, ready, failed, up_to_date, available, or installing. */
    phase: string;
    /** The release that was found, or null. */
    version: string | null;
    /** A sentence for a failure or "already current", or null. */
    message: string | null;
    /** Whether a newer release downloads without asking. */
    auto_download: boolean;
    /** The version compiled into this binary. */
    current_version: string;
}
export function update_status(): UpdateStatus;
/** Replace this install with the verified download and relaunch. */
export function install_update(): null;
/** Hide the update prompt until the next check. */
export function dismiss_update(): null;
/** Look for a release now, and download it even when auto-download is off. */
export function check_for_updates(): null;
/** `auto_update_download`. Off is `0`; anything else leaves downloading on. */
export function set_auto_update_download(enabled: boolean): null;
export function list_profiles(): ProfileSummary[];
export function forms_catalog(): FormCatalogEntry[];
export function get_setting(key: string): string | null;
export function set_setting(key: string, value: string): null;

export interface AuthState {
    /** whether first-run setup has chosen Solo or Help desk; safe for a client to know. */
    setup_complete: boolean;
    /** null on a fresh install that has not chosen yet; null in a client session. */
    mode: "solo" | "helpdesk" | null;
    /** solo: the owner's TIN root; helpdesk: "000000000"; null if unset. */
    admin_root: string | null;
    /** solo: the owner taxpayer's PIN; helpdesk: the admin PIN setting. */
    has_admin_pin: boolean;
    has_admin_totp: boolean;
    has_recovery_key: boolean;
    /** Touch ID / account password (macOS) or Windows Hello can confirm the admin. */
    mac_login_available: boolean;
}
export interface ProfileAuth {
    has_pin: boolean;
    has_totp: boolean;
}
export interface TotpSecret {
    secret: string;
}
export interface RecoveryKey {
    /** Shown once, e.g. "7K3M-Q9TB-0XWD-H2RE"; only its hash is kept. */
    recovery_key: string;
}
export function profile_detail(tin: string): object;
export function save_profile(profile: object): object;
export function set_profile_archived(tin: string, archived: boolean): object;
export function delete_profile(tin: string): null;
/** Sets the PIN of the branch's taxpayer (one PIN per TIN root). */
export function set_profile_pin(tin: string, pin: string | null): null;
/** Sets the authenticator of the branch's taxpayer; setting needs a current code. */
export function set_profile_totp(tin: string, secret: string | null, token?: string): null;
export function auth_state(): AuthState;
/** PIN and authenticator of a taxpayer (TIN root), shared by every branch. */
export function taxpayer_auth(tin_root: string): ProfileAuth;
/** pin: exactly 4 digits, or null to clear. */
export function set_taxpayer_pin(tin_root: string, pin: string | null): null;
/** Set, change (`pin`) or clear (`null`) one client profile's PIN after the owner PIN in the same call matches. True means the write committed. */
export function set_client_pin(tin: string, pin: string | null, owner_pin: string): Promise<boolean>;
/** Set (with a current code from the app) or clear (null) a taxpayer's authenticator. */
export function set_taxpayer_totp(tin_root: string, secret: string | null, code?: string): null;
export function verify_taxpayer_pin(tin_root: string, pin: string): boolean;
export function verify_taxpayer_totp(tin_root: string, code: string): boolean;
/** Check a taxpayer PIN for sign-in and write the host's taxpayer sign-in record when it matches. */
export function sign_in_taxpayer_pin(tin_root: string, pin: string): boolean;
/** Check a taxpayer authenticator code for sign-in and write the host's taxpayer sign-in record when it matches. */
export function sign_in_taxpayer_totp(tin_root: string, code: string): boolean;
/** Check the admin PIN and, when it matches, write this taxpayer's host sign-in record for an admin override. */
export function open_taxpayer_with_admin_pin(tin_root: string, pin: string): boolean;
/** Check the admin authenticator code and, when it matches, write this taxpayer's host sign-in record for an admin override. */
export function open_taxpayer_with_admin_totp(tin_root: string, code: string): boolean;
/** solo: the owner taxpayer's PIN; helpdesk: the admin PIN. false when not set up. */
export function verify_admin_pin(pin: string): boolean;
export function verify_admin_totp(code: string): boolean;
/** Help desk refuses to clear the PIN while there is no admin authenticator. */
export function set_admin_pin(pin: string | null): null;
/** Setting needs a current code; help desk refuses to clear it while there is no admin PIN. */
export function set_admin_totp(secret: string | null, code?: string): null;
/** First launch, after creating the owner's taxpayer. Refused once set up. */
export function setup_solo(tin_root: string): null;
/** First launch for a help desk: admin PIN plus a new recovery key. Refused once set up. */
export function setup_helpdesk(pin: string): RecoveryKey;
/** Admin only: make this taxpayer the owner (solo), from solo or help desk. Needs the current admin PIN or code; the taxpayer needs a PIN or authenticator and an active branch. Help desk's admin PIN and authenticator are removed. Answers a new recovery key. */
export function change_owner(tin_root: string, pin: string | null, code: string | null): RecoveryKey;
/** Admin only: switch from solo to help desk with a new admin PIN. Needs the current admin PIN or code. Answers a new recovery key. */
export function change_to_helpdesk(pin: string | null, code: string | null, new_pin: string): RecoveryKey;
/** Replace the admin recovery key. Needs the app set up. */
export function create_recovery_key(): RecoveryKey;
/** Single use: true (and the key is forgotten) on a match; case, dashes and spaces ignored. */
export function use_recovery_key(key: string): boolean;
/** Touch ID / account password (Windows Hello on Windows); false elsewhere or when cancelled. */
export function mac_login(reason: string): Promise<boolean>;
/** Archive or unarchive every branch. Archiving the admin taxpayer is refused. */
export function set_taxpayer_archived(tin_root: string, archived: boolean): null;
/** Delete the taxpayer and every branch. Refused for the admin taxpayer. */
export function delete_taxpayer(tin_root: string): null;
export function generate_totp_secret(account: string): TotpSecret;
export function delete_setting(key: string): null;

export interface DraftSummary {
    id: number;
    tin: string;
    form_code: string;
    taxable_year: number;
    quarter: number | null;
    month: number | null;
    status: "Draft" | "Queued" | "Submitted" | "Confirmed" | "Paid";
    updated_at: string;
}
export function list_drafts(tin: string, year: number): DraftSummary[];
export function get_form_draft(tin: string, form_code: string, year: number, quarter: number | null): object | null;
export function save_form_draft(tin: string, form_code: string, year: number, quarter: number | null, status: string, data: object): number;
export function list_queued(): DraftSummary[];
export function queue_form_draft(tin: string, form_code: string, year: number, quarter: number | null): number;
export function cancel_queued(tin: string, form_code: string, year: number, quarter: number | null): null;
/** A queued return whose send has an unknown outcome (`send.stage` "needs_attention"): "received", the BIR's confirmation email came, makes it Submitted; "not_received" puts it back to Draft. `period` is 2551Q's quarter, 1601C's month, else the stored period (null is 0). Refused unless the return is waiting for this answer. */
export function resolve_unknown_send(tin: string, form_code: string, year: number, period: number | null, answer: "received" | "not_received"): null;
export interface TaxDeadline {
    id: number | null;
    form_type: string;
    due_date: string;
    description: string;
}
export function list_deadlines(): TaxDeadline[];
export interface ImportResult {
    kind: "database" | "profile" | "invalid" | "cancelled";
    restored?: number;
    kept_newer?: number;
    unmatched?: number;
    skipped_mid_send?: number;
    kept_tie?: number;
    kept_further_along?: number;
    kept_device_mid_send?: number;
    kept_file_undated?: number;
    undated?: number;
    queued_as_draft?: number;
    duplicates_merged?: number;
    profiles_refused?: number;
    profiles_merged?: number;
    profile_details_kept?: number;
    profile_details_filled?: number;
    unreadable_parts?: string[];
}
/** Import a profile or database archive under the host's open dialog. The page never passes a path — the host chooses the file. */
export function import_archive(): Promise<ImportResult>;
/** #523: Undo this import — the newest safety copy of the open room goes back exactly as the data was before the import; what is here now is kept as a copy first, so the undo can itself be undone. Refused while one of the account's returns is being sent. */
export function undo_last_import(): { kind: "undone" };
/** #523: how many import safety copies the open room's folder holds — the Undo control's visibility. */
export function import_safety_copy_status(): { copies: number };
export interface ExportResult {
    kind: "exported" | "cancelled";
    path?: string;
}
/** The taxpayer's profile archive under the host's save dialog. A taxpayer with a PIN needs it as `pin`; the page never passes a path — the host chooses the file. */
export function export_profile(tin: string, pin?: string | null): Promise<ExportResult>;
export interface PrintPreview {
    render_key: string;
    preview_key: string;
}
export interface BackgroundJob {
    kind: "job" | "submission";
    id: number | null;
    tin?: string;
    form_code?: string;
    taxable_year?: number;
    quarter?: number | null;
    month?: number | null;
    name: string;
    job_type: string;
    cron_expr: string | null;
    status: string;
    retries: number;
    last_run_at: string | null;
    next_run_at: string | null;
    created_at: string;
    output_log: string | null;
}
export function list_background_jobs(): BackgroundJob[];
export function delete_background_job(id: number): null;
export function archive_background_job(id: number): null;
export function purge_archived_jobs(): null;
export interface JobLogTail {
    file_name: string;
    lines: number;
    content: string;
}
export function job_log_tail(): JobLogTail;
/** A screen failure (`error` / `warn` / `info` / `debug`) for the Logs tab and the daily log file. Secrets are redacted. */
export function record_screen_log(level: string, message: string): null;
/** Next UI command from the gpui-agent host, or null when none is waiting. */
export function agent_take(): string | null;
/** Pick up filings an assistant queued on the account server. Null when there is nothing to say. */
export function pull_device_filings(): { message: string; icon: string } | null;
/** True once the main window is up. False through the gate, first launch, and sign-in. */
export function shell_set_chrome(open: boolean): null;

export interface AccountConfirmationRow {
    id: string;
    tin: string;
    file_name: string | null;
    form_type: string | null;
    period: string | null;
    /** Unix seconds of the BIR's filing time; null when the feed item did not carry it. */
    bir_received_at: number | null;
    /** Unix seconds when the account server received the mail. */
    received_at: number;
    /** Unix seconds when the account server stored the item. */
    stored_at: number;
    size_bytes: number;
    sent_through_share: boolean;
    match_state: "pending" | "matched" | "missing_time" | "unmatched" | "shared";
    receipt_id: number | null;
    raw_fetched: boolean;
}
export function list_account_confirmations(): AccountConfirmationRow[];
/** Fetches the original mail the first time and keeps it on this device. */
export function fetch_account_confirmation(id: string): Promise<{ ready: boolean }>;
/** Opens the original mail already kept on this device. */
export function open_account_confirmation(id: string): void;

export interface MailBranch {
    /** This account's own row for the TIN and branch. */
    profile_id: string;
    /** The branch code, five digits. */
    code: string;
    /** What this account's row calls it; the page shows its own name where it has one. */
    name: string;
    /** The branch in one short name: "Head office", its own name, or "Branch 00003". */
    label: string;
    access: "own" | "lent";
}
/** The mail box of one TIN; its branches are a filter inside it. */
export interface MailBox {
    /** The nine digits, as 000-123-453. */
    tin: string;
    /** The head office's name, else the first branch's. */
    name: string;
    address: string;
    /** A test TIN: test letters only. */
    test: boolean;
    branches: MailBranch[];
}
export interface MailState {
    /** False: the page shows no Mail anywhere. */
    on: boolean;
    /** The first letters are here; until then an empty box says that they are on their way. */
    ready: boolean;
    /** Letters nobody of this account has read. */
    new_count: number;
    /** Another number whenever boxes, letters, read marks or waiting returns differ from before. */
    revision: number;
    boxes: MailBox[];
    /** Unix seconds of the server's last complete answer; null before the first. */
    checked_at: number | null;
    /** The last try failed: what is here is from the time before. */
    stale: boolean;
}
/** What a letter or a waiting return is for; month, quarter and day only where the kind has them. */
export interface MailPeriod {
    kind: "month" | "quarter" | "year" | "day";
    year: number;
    month: number | null;
    quarter: number | null;
    day: number | null;
}
export interface MailLetter {
    id: string;
    profile_id: string;
    /** With the branch, as 000-123-453-00000. */
    tin: string;
    file_name: string | null;
    /** The form's code, as "1601C"; null when the letter names none. */
    form: string | null;
    /** Its title in the app's form library. */
    form_name: string | null;
    /** Null when the letter names none, or one that does not read. */
    period: MailPeriod | null;
    /** The letter is for an amended return. */
    amended: boolean;
    /** Unix seconds when the BIR got the return; null when the letter does not say it. */
    bir_received_at: number | null;
    /** Unix seconds when the letter came in. */
    received_at: number;
    stored_at: number;
    access: "own" | "lent";
    /** A test letter, not from the BIR. */
    test: boolean;
    is_new: boolean;
    /** The text is on this device: it opens without a connection. */
    text_here: boolean;
}
export interface MailLetterText {
    from: string | null;
    to: string | null;
    date: string | null;
    subject: string | null;
    /** The letter as plain text, without links and pictures. */
    text: string;
}
/** A sent return whose letter has not come yet, as long as the app waits for it. */
export interface MailWaiting {
    /** With the branch, as 000-123-453-00000. */
    tin: string;
    form: string;
    /** The form's title in the app's form library. */
    form_name: string | null;
    period: MailPeriod | null;
    amended: boolean;
    /** Unix seconds; null when the return does not say it. */
    sent_at: number | null;
    /** As in ReturnRow: opens exactly this return. */
    return_key: number | null;
}
export function mail_state(): MailState;
/** Every letter in a box, the newest first: by the time the BIR got the return, else by the time the letter came in. */
export function list_mail(): MailLetter[];
/** Sent returns without a letter, only of branches with a box, the last sent first. */
export function mail_waiting(): MailWaiting[];
/** Fetches the letter the first time and keeps it on this device. Does not mark it read. Throws the sentence to show. */
export function open_mail_letter(id: string): Promise<MailLetterText>;
/** Read at once on this device; the account hears it with the next check. */
export function mark_mail_read(ids: string[]): void;
/** Asks the server for new letters, at most once a minute. A failed try is no error: `stale` says it. */
export function check_mail(): Promise<void>;

export interface CloudAccountStatus {
    server_url: string;
    server_url_source: string;
    /** The account site's address (where sign-in and account pages open). Empty when it is not a valid address. */
    account_url: string;
    signed_in: boolean;
    email: string | null;
    user_id: string | null;
    offline: boolean;
    practice: boolean;
    detail: string;
}
export interface CloudAccountGate {
    unlocked: boolean;
    offline: boolean;
    server_url: string;
    email: string | null;
    detail: string;
}
export function cloud_account_status(): CloudAccountStatus;
export function cloud_account_gate(): CloudAccountGate;
export function cloud_account_refresh(): Promise<CloudAccountStatus>;
export function cloud_account_sign_out(): Promise<CloudAccountStatus>;
export function cloud_account_session_opened(): null;
export function cloud_account_session_closed(): null;
/** Counts server-ended sign-ins whose close ran in this process; the shell compares generations so the gate returns on every platform. */
export function cloud_account_server_ended_notice(): number;
/** Counts server-ended sign-ins after the end is known but before the room closes. Reading it under a watcher key is that shell watch's heartbeat for the bounded pre-close save wait. */
export function cloud_account_server_ending_notice(watcher: string): number;
/** The shell finished its non-blurring pre-close save for exactly one server-ending generation. */
export function cloud_account_server_ending_save_done(watcher: string, generation: number): null;
/** The shell's server-ending watch unmounted: its watcher registration goes with it. */
export function cloud_account_server_ending_unwatch(watcher: string): null;
/** Whether the signed-in account signs in on this device for the first time (the welcome line shows); a first time is recorded. False, and nothing recorded, when no account is signed in. The page learns nothing else: what the device keeps is a keyed hash, host-only. */
export function welcome_first_time(): boolean;

export interface CloudEmailStep {
    /** "expired" comes from cloud_account_email_pending alone: the kept request's code ran out while the app was closed. */
    step: "code" | "refused" | "restart" | "expired";
    email: string;
    code_length: number;
    /** What is left of the newest code's time, in seconds. */
    expires_in: number;
    /** How long the newest code works in all, in seconds, as the server said when it was sent. */
    code_life: number;
    resend_in: number;
    message: string | null;
    retry_after: number | null;
}
export interface CloudEmailCheck {
    outcome: "approved" | "wrong" | "expired" | "too-many" | "wait" | "restart" | "error";
    message: string | null;
    attempts_left: number | null;
    status: CloudAccountStatus;
}
export function cloud_account_email_start(email: string): Promise<CloudEmailStep>;
export function cloud_account_email_verify(code: string): Promise<CloudEmailCheck>;
export function cloud_account_email_resend(): Promise<CloudEmailStep>;
export function cloud_account_email_cancel(): null;
export function cloud_account_email_pending(): CloudEmailStep | null;

export interface CloudPinResetStep {
    step: "code" | "unavailable";
    expires_in: number;
    message: string | null;
}
export interface CloudPinResetCheck {
    outcome: "verified" | "wrong" | "expired" | "unavailable";
    message: string | null;
}
export function cloud_pin_reset_start(device_name: string | null): Promise<CloudPinResetStep>;
export function cloud_pin_reset_verify(code: string): Promise<CloudPinResetCheck>;
export function cloud_pin_reset_cancel(): null;

export interface ClientHandoffState {
    /** Whether the device offers client sign-in. */
    enabled: boolean;
    /** A taxpayer client scope is active now; never which TIN it is. */
    client_active: boolean;
}
/** Read the client-handoff switch. */
export function client_handoff_state(): ClientHandoffState;
/** Write the client-handoff switch. Turning it off requires that package A's owner PIN check has unlocked this room. */
export function set_client_handoff(enabled: boolean): null;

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

export interface ScreenFormIndexEntry {
    c: string;
    t: string;
    rev: string;
    freq: string;
    pages: number;
    n: number;
    q: number;
    /** What New return asks first: the return's date, the month or quarter it names itself, or (`form`) nothing, since the form asks for its period. Absent or null: one of the year's periods. */
    asks?: { what: "date" | "month" | "quarter" | "form"; label: string } | null;
}
/** A BIR confirmation whose file name two or more Submitted returns share: the filer says which one it is for. */
export interface ReceiptQuestion {
    receipt_id: number;
    /** When the BIR received the file, as its mail says. */
    received: string;
    /** The returns it fits, this one first, each by what tells it from the others: the buyer or seller, the amount to pay, when it was sent. */
    returns: { draft_id: number; party: string | null; amount: number | null; submitted_at: string | null }[];
}
export interface ScreenFormError {
    field: string;
    message: string;
    keys: string[];
    /** A notice the filer may mark checked without changing anything: the token `screen_form_check_notice` takes, and its button's label. */
    dismiss?: string;
    dismiss_label?: string;
    /** The stored return the message is about (`screen_form_open`'s year, period and key), and its button's label. */
    open?: { year: number; period: number; key: number; label: string };
}
export type ScreenFormStatus = "Draft" | "Queued" | "Submitted" | "Confirmed" | "Paid";
export interface ScreenFormProfilePrerequisite {
    field: "business_start_date" | "income_tax_election";
    label: string;
    message: string;
}
export interface ScreenFormOpened {
    form_code: string;
    year: number;
    period: number;
    status: ScreenFormStatus;
    editable: boolean;
    /** A certificate never filed with the BIR (2307): the page draws no queue or submit control. */
    never_filed?: boolean;
    /** Missing profile context, decided by the form's own rules; advisory, not new Queue blocks. */
    profile_prerequisites?: ScreenFormProfilePrerequisite[];
    /** The period column the draft is stored under: pass it to queue and print. */
    stored_period: number | null;
    draft: object;
    values: Record<string, string>;
    options: Record<string, ScreenFormOption[]>;
    locks: Record<string, string>;
    /** Boxes the taxpayer profile filled (the page tucks and marks them); a box it left blank is not here and not locked. */
    profile: string[];
    /** Filled profile boxes the filer may open with Edit; pass the opened ones to `screen_form_fill` as `unlocked`. */
    profile_edit: string[];
    /** Opened from the Form library: a blank sample; saved once its period is set, it becomes that period's return. */
    sample: boolean;
    /** A sample's boxes shown blank while its period is not set: its period parts and everything that follows the period. */
    blank: string[];
    /** A sample's held box that cannot be typed: what it waits for (shown in the box). */
    needs: Record<string, string>;
    /** A printed box the filer cannot fill here, while it shows blank: why, in the filer's words (the schema's reviewed `why`; shown in the box). */
    whys: Record<string, string>;
    /** A blank box's reason, shown in the box: what it waits for (a rate its row's ATC, a tick box the amount that ticks it, a date the return it is started with). */
    waits: Record<string, string>;
    /** An untouched date whose message the page holds until it is edited or Check / Save is pressed (1800/1801 item 1). */
    quiet?: { field: string; keys: string[] } | null;
    /** Why each locked box is shut, in the filer's words (drawn under its item while the box shows blank). */
    lock_notes: Record<string, string>;
    /** A sample's period parts: page inputs (never draft writes) the filer sets the period with. */
    period_parts: ScreenFormPeriodPart[];
    /** A sample rebuilt for a period its filer completed. */
    period_set: boolean;
    /** An amended return's filed version, kept in its history (null when never amended): open it with `screen_form_filed_original`. */
    filed_original?: { id: number; status: string; filed_on: string | null } | null;
    /** Set on the read-only view of a filed original. */
    filed_original_view?: { status: string; filed_on: string | null };
    /** When a return was sent to BIR and confirmed (a read-only view says so). */
    submitted_at: string | null;
    /** The send `submitted_at` names was a dry run: the worker only simulated it and nothing reached BIR. False for a real send and for every return sent before this was recorded. */
    submitted_dry_run: boolean;
    /** That send went to the local mock relay (docs/relay.md), not to BIR. False for every other send. */
    submitted_via_relay: boolean;
    /** That send went feed-path through a file grant: the BIR's confirmation goes to the TIN owner's Buwiz account, never this account's feed. */
    confirmation_owner_only: boolean;
    confirmed_at: string | null;
    /** What the page says about the stored return's send (refused, held, waiting, needs attention, sent ...); null for a sample, a new return, and where the status says it all. */
    send: SendState | null;
    /** The account-server confirmation matched to this return, including one whose BIR time is missing; null when none matches. */
    account_confirmation?: AccountConfirmationRow | null;
    /** A Submitted return: a BIR confirmation that fits it and another return alike (`screen_form_receipt_answer`); null when there is none. */
    receipt_question?: ReceiptQuestion | null;
    /** A new amended return (`screen_form_amend`): the status of the filed return it amends. */
    amends?: ScreenFormStatus;
    /** Boxes another answer turns off right now, each with its tag ("Needs item 13 = Yes"; the page fades them). */
    off: Record<string, string>;
    /** Each party's Surcharge, Interest and Compromise boxes: locked at the computed amounts until Edit penalties opens them (sent as `unlocked`). */
    penalties: ScreenFormPenalties[];
    /** Each pooled address (by its first line) as the draft holds it: the page shows this, never the field map's cut lines. */
    pools: Record<string, string>;
    /** The lettered pages this Draft's added rows print on ("Page 2-A"), and the box where the filer counts attachments; null when there are none. For the line under that box only. */
    extra_pages?: ScreenFormExtraPages | null;
    /** Rows the return holds past a table's last row on the page: the table's first box -> what the page says under it. Empty when every row shows. */
    held_rows?: Record<string, string>;
    /** Open boxes the form put an amount in and the filer may type over: what the page says under each (2000's Schedule 1 tax due). */
    tips?: Record<string, string>;
    /** A stored Draft whose profile boxes the filer did not edit followed a later tax-profile change (saved): what changed ("RDO 050 → 043"). Empty when nothing moved. */
    profile_updates?: string[];
    /** A Draft saved before it recorded its profile baseline (or reverted to Draft): its unedited profile boxes that differ from the profile now ("RDO 039 (profile 043)"), not changed; `screen_form_use_profile` applies them. */
    profile_differs?: string[];
    /** One-time notes this opening offers (`key`, `text`); show the ones `screen_form_notes_seen` records. */
    notes?: { key: string; text: string }[];
    /** Boxes filled from the previous return (`last`) or from the template (`template`) when this return was created. Stored with the return. A radio item is named by each of its radios, the keys the page draws. */
    kept: Record<string, "last" | "template">;
    /** Automatic stops as box keys: boxes the user filled in the previous return that the carry rule does not copy (amounts and dates). Stored with the return when it is created. Empty for a first return. */
    auto_stops: string[];
    /** The user's own "Stop here" switches for this branch and form: true = always a stop, false = never. */
    stop_edits: Record<string, boolean>;
    /** Boxes that may carry a "Stop here" switch (user boxes: not computed, not locked, not profile), a radio item by each of its radios. */
    stoppable: string[];
    errors: ScreenFormError[];
    /** A Draft's tax facts that are not set and change what it files: messages on the row of the fact's card (Queue refuses while any is here). */
    fact_errors?: ScreenFormError[];
    /** A Draft's cards: one per fact its form reads that the tax profile has not set for its year. */
    asks?: ScreenFormAsk[];
    /** The filled profile boxes Edit may open, and the boxes that answer a fact with a writable box of its own (Q1 P1b), that "Save to profile" can write back, with the field, a note for the row, and `profile`: the value the profile makes for the box (the page asks only when the answer differs). */
    profile_save?: Record<string, { field: "name" | "rdo_code" | "registered_address" | "zip_code" | "phone" | "email" | "line_of_business" | ScreenFormFact; label: string; note: string; profile?: string }>;
    /** The profile field ids (`profile_save`'s `field`) answered "Only this return" for this return's taxpayer and tax year (Q1·a): the page does not ask them again. A saved field is asked about again once its box differs from the profile. */
    profile_asked?: string[];
    /** The host could not read remembered profile asks; the page does not ask again in this session. */
    profile_ask_unknown?: boolean;
    /** Boxes whose opening values are guesses for the filer to confirm (Draft only). */
    guessed?: string[];
    /** A return past Queued: what the tax profile changed after it was filed ("RDO 039 (profile now 043)", "EOPT tier"). The return keeps what was filed. */
    profile_changed?: string[];
}
export type ScreenFormFact = "birth_date" | "tax_classification" | "income_tax_election" | "eopt_tier"
    | "business_start_date" | "line_of_business" | "is_government_withholding_entity" | "atc_codes";
export interface ScreenFormAsk {
    fact: ScreenFormFact;
    /** The box the card sits at; null: the top of the first part. */
    key: string | null;
    label: string;
    control: "date" | "choice" | "text";
    /** A choice card's answers: `value` is what `set_year_facts` takes, `short` its chip label (F2). */
    choices: { value: unknown; label: string; short?: string }[] | null;
    /** The card's sentence: what is asked, and that the answer goes to the tax profile for every later return. */
    note: string;
}
export interface ScreenFormPeriodPart {
    key: string;
    part: "year" | "month" | "year_end_month" | "day" | "quarter" | "date";
    /** For a quarter's tick box: which quarter. */
    quarter: number | null;
}
export interface ScreenFormExisting {
    form_code: string;
    year: number;
    period: number;
    label: string;
    status: ScreenFormStatus;
    updated_at: string;
    total_payable: number | null;
    /** What the page may offer: `load` (a draft), `view` (read-only), `amend` (reached BIR, and the form has an amended-return answer), `another` (one more return for the same day: 1606 and 1706), `keep`. */
    actions: ("load" | "view" | "amend" | "another" | "keep")[];
    submitted_at: string | null;
    /** The send `submitted_at` names was only simulated (a dry run): nothing reached BIR. */
    submitted_dry_run: boolean;
    confirmed_at: string | null;
}
export interface ScreenFormSamplePeriod {
    complete: boolean;
    /** New return's date is one the form's own item 1 check refuses: its message. */
    refused?: string;
    /** A stored return of the form already has this period. */
    existing?: ScreenFormExisting;
    /** No stored return: a fresh sample built for exactly this period. */
    sample?: ScreenFormOpened;
    /** What `screen_form_open` takes for it: year, period, and the exact stored key (`key`, an existing answer) or the key a new return starts under (`new_key`, with `new_key_from`: the sample it was offered for, its `created_at`, which the open passes back); null: start it with New return. */
    opens?: { year: number; period: number; key: number | null; new_key?: number | null; new_key_from?: string | null } | null;
}
export interface ScreenFormPenalties {
    keys: string[];
    /** Each box whose component the filer typed: the others show the computed amounts and carry the computed mark. */
    typed?: string[];
    /** The filer entered the amounts: they file instead of the computed ones; blanks go back to the computed. */
    edited: boolean;
    /** The amounts are kept as entered before penalties were computed (1701Q, 1701): "Use the computed amounts" works once Edit opens them. */
    kept?: boolean;
    /** The party is on the return as it stands (a spouse's column with no spouse is not): only then is Edit offered. */
    applies: boolean;
}
export interface ScreenFormFilled {
    draft: object;
    profile_prerequisites?: ScreenFormProfilePrerequisite[];
    values: Record<string, string>;
    options: Record<string, ScreenFormOption[]>;
    rejected: Record<string, string>;
    penalties: ScreenFormPenalties[];
    /** Each pooled address (by its first line) as the draft holds it: the page shows this, never the field map's cut lines. */
    pools: Record<string, string>;
    /** A sample's boxes still blank (null for a return). */
    blank?: string[] | null;
    /** Rows the filer typed that this edit removed (an answer that closes a section, a cleared ATC): the page asks `message` first and offers Undo with `done`. `inline_clearances` and `clearance_generation` identify this preview's clearance report, so Cancel can forget exactly it. */
    removes?: { message: string; done: string; rows: number; inline_clearances?: string[]; clearance_generation?: number } | null;
    /** Delete row removed a backing row object. False means the drawer held only tentative input and there is no draft row to Undo. */
    row_removed?: boolean;
    /** Locks this fill opened or shut (a folded item, a box an answer shuts): the reason, or null to open the box; `relock_notes` holds each one's note. */
    relocks?: Record<string, string | null>;
    relock_notes?: Record<string, string | null>;
    /** The lines under the open boxes the filer may type over, as this fill leaves them (see `ScreenFormOpened.tips`). */
    tips?: Record<string, string>;
    /** The row this fill wrote, when the return re-sorted its rows (rows kept in a code's order): each box the fill wrote, to the same box of the row's new number. The row's drawer follows it there. */
    moved_rows?: Record<string, string>;
    /** The rows changed order and no row is certain to be the one this fill wrote: the open row drawer closes, and the filer opens the row again by its code. */
    rows_resorted?: boolean;
}
export interface ScreenFormValidated {
    draft: object;
    values: Record<string, string>;
    options: Record<string, ScreenFormOption[]>;
    errors: ScreenFormError[];
    /** Boxes another answer turns off right now, each with its tag. */
    off: Record<string, string>;
    penalties: ScreenFormPenalties[];
    /** Each pooled address (by its first line) as the draft holds it: the page shows this, never the field map's cut lines. */
    pools: Record<string, string>;
    /** A sample's boxes still blank (null for a return). */
    blank?: string[] | null;
    /** The lettered pages the added rows print on (see `ScreenFormOpened.extra_pages`). */
    extra_pages?: ScreenFormExtraPages | null;
    /** Rows held past what a table shows (see `ScreenFormOpened.held_rows`). */
    held_rows?: Record<string, string>;
    /** The blank boxes' reasons that move with an answer (see `ScreenFormOpened.waits`): a rate its row's ATC has none of. */
    waits?: Record<string, string>;
    /** A Draft's tax facts that are not set and change what it files (see `ScreenFormOpened.fact_errors`). */
    fact_errors?: ScreenFormError[];
}
export interface ScreenFormExtraPages {
    /** The box where the filer types how many sheets are attached. */
    key: string;
    /** Each extra page as it prints, in order: "Page 2-A", "Page 2-B". */
    labels: string[];
}
export interface ScreenFormOption {
    value: string;
    label: string;
    /** Selected by the typed draft when multiple choices share a code. */
    selected?: boolean;
}
export interface ScreenFormSaved {
    /** A Form library sample: false when its period already has a stored return (nothing saved; `existing` and `opens` are the offer). */
    saved?: boolean;
    existing?: ScreenFormExisting;
    /** What opens the saved return now (`screen_form_open`'s year, period and key): the return a sample became, or a Draft its item 1 date names, which moves with that date; null for every other return. */
    opens?: { year: number; period: number; key: number | null } | null;
    id?: number;
    status?: ScreenFormStatus;
    stored_period?: number | null;
    draft?: object;
}
export function screen_form_schema(form_code: string): object;
export function screen_forms_index(): ScreenFormIndexEntry[];
/** `key`: the exact stored return (a transaction's MMDD, 2553's quarter; gone, the open fails), else the latest of the period. `new_key`: no stored return, a new one started under that key (the typed date); `new_key_from`: the sample the host offered `new_key` for (its `created_at`). */
export function screen_form_open(tin: string, form_code: string, year: number, period: number, key?: number | null, new_key?: number | null, new_key_from?: string | null): Promise<ScreenFormOpened>;
/** The Form library's blank sample of a form for this taxpayer: reads no stored return and computes no penalty (its draft is marked). Saved once its period is set, it becomes that period's return; queue and print take the saved return. `started`: New return starts it, with the template's or the last return's answers. */
export function screen_form_sample(tin: string, form_code: string, started?: boolean): Promise<ScreenFormOpened>;
/** A sample's typed period parts (key -> value), or New return's answer (`{date: "MM/DD/YYYY"}`, `{year, month}` or `{year, quarter}`): incomplete, refused, an existing stored return, or a fresh sample for that period. `started`: New return starts it, with the template's or the last return's answers. */
/** A NEW amended return copied from a stored one that reached BIR; nothing is stored until it is saved. The filed version is kept in this return's history. */
export function screen_form_amend(tin: string, form_code: string, year: number, period: number, key?: number | null): Promise<ScreenFormOpened>;
/** An amended return's filed version from its history, read-only. */
export function screen_form_filed_original(form_code: string, snapshot_id: number): Promise<ScreenFormOpened>;
/** `parts.another: true`: one more return for a day that has one, where `existing` offers `another`. */
export function screen_form_sample_period(tin: string, form_code: string, parts: Record<string, string | number | boolean>, started?: boolean): Promise<ScreenFormSamplePeriod>;
/** `unlocked`: profile boxes the page has open (opened with Edit, or left blank by the profile); their edits stay on this return and never reach the profile. `forget`: choice boxes whose answer is dropped before the edits apply, so the form asks again (the agent's fill left them unanswered). */
export function screen_form_fill(form_code: string, draft: object, edits: Record<string, string | number | boolean | null>, unlocked?: string[], forget?: string[]): ScreenFormFilled;
/** Remove one schedule row from the draft and compact the backing row list. `row_keys` are the visible keys of the row the page deletes. This is the row operation itself, not a side-effect clear: it never raises `removes`; the page offers Undo from the draft it already holds. */
export function screen_form_remove_row(form_code: string, draft: object, row_keys: string[]): ScreenFormFilled;
/** "Use profile values" on a draft that differs from the tax profile (`profile_differs`), and "Update from tax profile": every profile box the filer did not edit takes the profile's value, and they follow later profile changes. `facts`: facts just answered from the return's cards; then only the boxes they fill move, and one the filer typed or picked on this return keeps its value. Nothing is saved; save the draft. `asks`: the cards still asked. */
export function screen_form_use_profile(form_code: string, year: number, period: number, draft: object, facts?: ScreenFormFact[]): ScreenFormFilled & { asks: ScreenFormAsk[] };
export function screen_form_validate(form_code: string, draft: object): Promise<ScreenFormValidated>;
/** Save a draft. A Form library sample saves only once its period is set, never over a stored return of that period (answering the offer instead); an entry-numbered form takes its next free entry. */
export function screen_form_save(form_code: string, draft: object, expected?: object | null): ScreenFormSaved;
/** Print preview of a saved draft (opens the filled official sheet in the in-app preview window). */
export function screen_form_print(form_code: string, draft: object): { render_key: string; preview_key: string };
/** Print preview of a Form library sample as the page holds it, staged edits included and its held boxes blank. Nothing is saved and no period is needed; the preview then follows `screen_form_preview_sync`. */
export function screen_form_print_sample(form_code: string, draft: object, edits: Record<string, string | number | boolean | null>, unlocked?: string[]): { render_key: string; preview_key: string };
/** Live sync: re-fill the open print preview for this form from the draft plus staged edits (in memory). No-op when no preview is open. */
export function screen_form_preview_sync(form_code: string, draft: object, edits: Record<string, string | number | boolean | null>, unlocked?: string[]): boolean;
/** What Queue does with the tax facts this return reads that are not set: `blocks` stop it (validation messages on the row of the fact's card), `warns` are said once in the Queue confirmation. Queue itself refuses while anything blocks. */
export function screen_form_queue_check(form_code: string, draft: object): { blocks: ScreenFormError[]; warns: string[] };
/** "Save to profile too": the boxes `keys` (`ScreenFormOpened.profile_save`) of a saved Draft go to the tax profile through the function owning each field; the profile boxes equal the profile again and the return is saved. A fact box's answer goes as the profile takes it; one with no profile meaning is refused ("That answer cannot be saved to the tax profile."), an empty box too ("Email is empty on this return, so the tax profile keeps what it has."), and nothing is written. `saved`: the fields' labels; `notes`: a branch that followed the head office now has its own value. */
export function screen_form_save_to_profile(form_code: string, year: number, period: number, draft: object, keys: string[]): { draft: object; values: Record<string, string>; pools: Record<string, string>; saved: string[]; notes: string[] };
/** Remember the "Save to profile?" answer for a taxpayer, tax year and profile field (`ProfileField::id()`, e.g. "line_of_business", "birth_date", "rdo_code"): `profile_ask:<tin>:<year>:<field>` in the host settings, so the page asks a field that was kept on the return only once (Q1·a). `answer` is "save" or "only"; the return itself is not changed and a later tax year asks again. */
export function screen_form_profile_asked(tin: string, year: number, field: string, answer: "save" | "only"): null;
/** Queue a saved draft; 1601C and 2551Q use queue_form_draft instead. */
export function screen_form_queue(form_code: string, draft: object): number;
/** Take a queued draft out of the queue; 1601C and 2551Q use cancel_queued. */
export function screen_form_cancel_queue(form_code: string, draft: object): null;
/** Record one-time notes (`ScreenFormOpened.notes` keys) as seen, each only if not yet recorded; the keys this call recorded, which are the notes to show. */
export function screen_form_notes_seen(keys: string[]): string[];
/** Mark a notice (`ScreenFormError.dismiss`) of a saved draft checked; the return is not changed. */
export function screen_form_check_notice(form_code: string, draft: object, token: string): null;
/** The filer's answer to `ScreenFormOpened.receipt_question`: the confirmation is for the stored return draft_id. False when it no longer fits (nothing confirmed). */
export function screen_form_receipt_answer(form_code: string, draft: object, receipt_id: number, draft_id: number): boolean;
/** Forget exactly one preview's inline-clearance report after the filer cancels its removal question. */
export function screen_form_forget_inline_clearances(draft: object, generation: number, gates: string[]): null;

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

export interface LegacySkippedFile {
    /** The file's name, without its folder. */
    file: string;
    /** Why it was not read, in words ("not an XML file", "could not decrypt return" ...). */
    reason: string;
}
export interface LegacyScanSummary {
    /** "scanned": there is something to import and the host holds the scan for legacy_import; "empty": an eBIRForms folder with no
     *  taxpayer and no filed return in it; "not_ebirforms": the folder has no profile or IAF_RDO_Copy folder. Nothing is held unless "scanned". */
    kind: "scanned" | "empty" | "not_ebirforms";
    /** The number to hand legacy_import; 0 unless kind is "scanned". */
    scan: number;
    /** The folder that was read. */
    folder: string;
    /** Taxpayers (TIN and branch) the profiles and filed returns name. */
    taxpayers: number;
    /** Filed returns (Final Copies) that can be imported. */
    filed_returns: number;
    /** Saved drafts (savefile): counted, never imported. */
    drafts: number;
    /** Files that were not read, with the reason. */
    skipped: LegacySkippedFile[];
}
export type LegacyScanAnswer = LegacyScanSummary | { kind: "cancelled" };
export interface LegacyStandardFolder {
    index: number;
    path: string;
}
/** The standard places the old program installs to (C:\eBIRForms, also on the system drive) that exist on this computer: always empty off Windows. */
export function legacy_standard_folders(): LegacyStandardFolder[];
/** Opens the host's folder dialog and reads the eBIRForms folder the person picks (the installation, its profile or its IAF_RDO_Copy folder). Takes no path. */
export function legacy_scan_folder(): Promise<LegacyScanAnswer>;
/** Reads the standard folder at `index` of legacy_standard_folders, looked up again now. */
export function legacy_scan_standard(index: number): LegacyScanSummary;
export interface LegacyImportReport {
    taxpayers_created: number;
    taxpayers_updated: number;
    taxpayers_unchanged: number;
    /** Empty details of a taxpayer filled from the old program (what was already there is kept). */
    fields_filled: number;
    returns_imported: number;
    returns_already_present: number;
    /** Files the scan skipped. */
    skipped: number;
}
/** Imports the scan the person reviewed (`scan` from its summary). Refused when there is none, it is another one, or the folder or the open database changed since. */
export function legacy_import(scan: number): LegacyImportReport;
/** Lets go of the held scan (the review was cancelled). */
export function legacy_scan_cancel(): null;
/** One return that was filed in BIR's official eBIRForms and imported. Records only: no file bytes, no field values, nothing to send. */
export interface LegacyFiledReturn {
    /** The row's number, to key a list by. */
    id: number;
    /** The form as the old program named it: the id it matched to a form this app knows ("1601Cv2018"), else the name in the file's name. */
    form: string;
    /** This app's code for that form ("1601C"), or null when it has none. */
    form_code: string | null;
    /** The period as the file's name wrote it: "062025" (month), "2026Q1" (quarter), "122026Q1" (fiscal quarter), "2025" (year), "03152026" (a date). */
    period: string;
    /** The amendment's number ("V2" is 2), or null for an original. */
    amendment_version: number | null;
    /** True for the copy that was e-mailed to BIR. */
    email_copy: boolean;
    /** The file's name in the old program's folder, without the e-mail address an e-mailed copy's name carries. */
    source_file: string;
    /** When it was imported, as the database writes it ("2026-11-17 08:30:00", UTC). */
    imported_at: string;
}
/** The returns imported from the old program for one branch's TIN (12 to 14 digits, dashes allowed), oldest import first; none for a TIN the import never named. */
export function list_legacy_filed_returns(tin: string): LegacyFiledReturn[];

export interface OwnerLockState {
    /** An account's room is open on this device. */
    room_open: boolean;
    /** This device's lock store was lost (device.db missing or made again): never unlocked, and no PIN may be set until the emailed reset. */
    store_lost: boolean;
    /** The room has an owner PIN, or the filing-file PIN that becomes it on first match. */
    has_pin: boolean;
    /** Any credential guards the room (a PIN, an authenticator, or biometrics): Set PIN is never a bypass. */
    has_credential: boolean;
    /** No PIN guards the room but the filing file's authenticator does: prove it, then Set PIN adopts ownership. */
    needs_totp: boolean;
    /** The authenticator proof for this sign-in epoch succeeded; Set PIN is required next. */
    totp_proven: boolean;
    /** A fresh email-code sign-in for this same account succeeded in this session; the next Set PIN is the reset. */
    reset_proven: boolean;
    /** A PIN-reset verification from this session is still waiting for its replacement PIN. */
    reset_waiting: boolean;
    /** This room came from a locked older file and its first owner PIN still needs a fresh proof in this process. */
    first_pin_proof_required: boolean;
    /** That fresh proof exists in this process; a relaunch or lock forgets it. */
    first_pin_proof_proven: boolean;
    /** The filing file still carries the administrator recovery key, so it can be offered as a proof. */
    recovery_key: boolean;
    /** The upgrade page's own device-login fallback is still available for this file on this device. */
    device_proof: boolean;
    /** Biometric unlock is switched on and still matches the enrolled biometry state stored with it. */
    biometrics_on: boolean;
    /** When the owner PIN was set (RFC 3339), or null. */
    set_at: string | null;
    /** This app's own check unlocked the room since its last lock, or the room has no credential (nothing to unlock). */
    unlocked: boolean;
    /** Wrong owner PINs in a row. */
    failures: number;
    /** Seconds left of the owner's current wait; 0 when none. */
    wait_secs: number;
}
/** The owner lock of the open room; reads the device store only. */
export function owner_lock_state(): OwnerLockState;
/** Set the owner PIN (exactly 4 digits) of the open room: one with no PIN yet, or one unlocked with its current PIN; refused while the store is lost. Hashed off the engine thread. */
export function set_owner_pin(pin: string): Promise<null>;
/** Check the owner PIN under the persisted limit, hashed off the engine thread. A filing-file PIN not yet adopted is checked first and becomes the owner PIN on its match. */
export function verify_owner_pin(pin: string): Promise<boolean>;
/** Check the filing file's authenticator in a TOTP-only room. A match permits the immediate Set PIN adoption; it does not unlock by itself. */
export function verify_owner_totp(token: string): boolean;
/** Lock the open room now. False, and nothing done, in a room with no owner PIN. */
export function lock_now(): boolean;

export type BiometricKind = "none" | "face_id" | "touch_id" | "windows_hello";
export type OwnerProof = "verified" | "cancelled" | "locked_out" | "unavailable" | "not_needed";

export interface OwnerBiometricState {
    /** The biometric this device can offer, or none. Never an account, taxpayer or TIN. */
    kind: BiometricKind;
    /** The room's switch is on and its stored Apple enrolled-biometry state still matches. */
    enabled: boolean;
}
/** The biometric unlock offer of the open room, checked off the engine thread. */
export function owner_biometric_state(): Promise<OwnerBiometricState>;

export interface OwnerBiometricAnswer extends OwnerBiometricState {
    /** How enabling ended; not_needed when the switch was turned off. */
    proof: OwnerProof;
}
/** Turn biometric unlock on or off for the open, PIN-unlocked room. Turning it on first proves the device owner. */
export function set_owner_biometrics(enabled: boolean): Promise<OwnerBiometricAnswer>;

export interface OwnerBiometricUnlock extends OwnerBiometricState {
    proof: OwnerProof;
    /** True only after the OS verified the enrolled biometry outside a client session; exactly what a correct owner PIN would release. */
    unlocked: boolean;
    /** True when the proof ended a stale client session and left the owner's room locked for the PIN or recovery key. */
    client_ended: boolean;
}
/** Unlock the open room with its enrolled biometry; cancelled or unavailable changes nothing. */
export function unlock_owner_biometric(): Promise<OwnerBiometricUnlock>;

export interface DeviceOwnerProof {
    proof: OwnerProof;
}
/** Prove the device owner, allowing the device passcode where the OS offers it; it never unlocks the room or resets a PIN by itself. */
export function prove_device_owner(): Promise<DeviceOwnerProof>;

/** The migration state the sign-in flow shows a page for after session_opened. */
export function migration_state(): {
    kind: "none" | "opening" | "moving" | "transient" | "permanent" | "moved_not_opened" | "offered" | "device_store" | "legacy_unlock";
    copy_saved: boolean;
    detail: string;
};
/** The transient page's Try again: the claim and the room open run again for the saved sign-in. */
export function migration_try_again(): void;
/** "Look again for the first app's data" (the palette action): clears a recorded keychain refusal and
 *  retries the staging with the person present (the store may prompt, bounded), then re-runs the account
 *  open so a staged database is claimed or offered. kind: staged (the first app's data was decrypted
 *  now), present (a legacy file already waits there — nothing of the first app's was staged), none
 *  (nothing to stage), refused (the key read failed again), error. opened says the account open was
 *  asked again because evidence waits at the legacy path. */
export function legacy_first_app_retry(): Promise<{ kind: "staged" | "present" | "none" | "refused" | "busy" | "error"; detail: string; opened: boolean }>;
/** The offer page's answer: `no` marks the file not this account's; `not_now` leaves it for the
 *  next launch; `add` imports the offered profiles into this account's room and sets the file aside. */
export function migration_offer_answer(answer: string): { restored: number; kept: number; skipped: number };

/** The locked older-data page's offered credential kinds; computer_login says the once-per-claim OS fallback is unused. */
export function legacy_unlock_state(): { offered: boolean; pin: boolean; authenticator: boolean; recovery_key: boolean; computer_login: boolean };
/** Try one old credential (`pin`, `authenticator`, `recovery_key`, `computer_login`). A match imports the data into this room. */
export function legacy_unlock_try(kind: string, secret: string): Promise<{ kind: "ok" | "wrong" | "wait" | "unavailable"; wait_secs: number; profiles: number; restored: number; kept: number; skipped: number }>;
/** Not mine: leave the older file exactly where it is, keep this account's empty room and do not offer it to this account again. */
export function legacy_unlock_not_mine(): void;
/** Not now: leave the older file exactly where it is and answer nothing — the page is dismissed for
 *  this open and comes back on a later one, because nothing is written and the note is recomputed at every open. */
export function legacy_unlock_not_now(): void;
/** How many returns of the open room are Queued or sending now — the sign-out confirm's count, no names. */
export function returns_waiting_count(): number;
/** The pre-rooms safety copy of the open room's claim, for Settings › Import / Export: kept-until
 *  date (unix), or the reason it is kept, or none when there is no copy. */
export function safety_copy_status(): { kind: "none" } | { kind: "until"; stamp: number } | { kind: "kept"; reason: string };
